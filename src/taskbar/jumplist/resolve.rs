//! AppID CRC-64 hashing, known-folder normalization, Start Menu `.lnk` fallback,
//! and indirect/environment string expansion.

use std::path::PathBuf;
use std::time::Instant;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_RoamingAppData, FOLDERID_System, FOLDERID_SystemX86,
    FOLDERID_UserProgramFiles, FOLDERID_Windows, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SHLoadIndirectString, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface};

use crate::taskbar::pins::{self, PinTarget};
use crate::taskbar::winwatch::PKEY_APP_USER_MODEL_ID;

/// CRC-64 polynomial Windows' shell uses to name Jump List files from an AppID.
const CRC64_POLY: u64 = 0x92C6_4265_D321_39A4;

/// Windows' AppID CRC-64 hash: reflected polynomial `0x92C64265D32139A4`,
/// initialised to `u64::MAX`, no final XOR, over uppercase UTF-16LE bytes,
/// formatted in hex without leading zeros.
pub fn appid_hash(app_id: &str) -> String {
    let mut crc = u64::MAX;
    for unit in app_id.to_uppercase().encode_utf16() {
        for b in unit.to_le_bytes() {
            crc ^= u64::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ CRC64_POLY } else { crc >> 1 };
            }
        }
    }
    format!("{crc:x}")
}

/// Replaces the longest matching known-folder prefix in `exe` with `{GUID}`.
pub fn normalize_known_folder(exe: &str, folders: &[(String, &str)]) -> Option<String> {
    if exe.is_empty() {
        return None;
    }
    let lower = exe.to_lowercase();
    let mut best: Option<(&str, &str)> = None;
    for (dir, guid) in folders {
        let dir_clean = dir.trim_end_matches('\\');
        if dir_clean.is_empty() {
            continue;
        }
        let prefix = format!("{}\\", dir_clean.to_lowercase());
        if lower.starts_with(&prefix) && best.is_none_or(|(b, _)| dir_clean.len() > b.len()) {
            best = Some((dir_clean, guid));
        }
    }
    best.map(|(dir, guid)| format!("{guid}{}", &exe[dir.len()..]))
}

/// Collects candidate AppIDs for an app in priority order without duplicates.
pub fn candidate_app_ids(win_aumid: Option<&str>, pin_entry: Option<&str>, exe: &str, folders: &[(String, &str)]) -> Vec<String> {
    fn push_unique(out: &mut Vec<String>, s: &str) {
        if !s.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    }
    fn push_aumid(out: &mut Vec<String>, id: &str) {
        push_unique(out, id);
        if let Some((family, mut app)) = id.split_once('!') {
            while let Some((base, _)) = app.rsplit_once('.') {
                if base.is_empty() {
                    break;
                }
                push_unique(out, &format!("{family}!{base}"));
                app = base;
            }
        }
    }

    let mut out = Vec::new();
    if let Some(id) = win_aumid {
        push_aumid(&mut out, id);
    }
    if let Some(entry) = pin_entry {
        match pins::pin_target(entry) {
            PinTarget::App(id) => push_aumid(&mut out, &id),
            PinTarget::Path(p) => {
                if p.to_lowercase().ends_with(".lnk") {
                    let keys = pins::keys_for(&p);
                    if let Some(id) = keys.aumid.as_deref() {
                        push_aumid(&mut out, id);
                    }
                    if let Some(target_exe) = keys.exe.as_deref() {
                        if let Some(norm) = normalize_known_folder(target_exe, folders) {
                            push_unique(&mut out, &norm);
                        }
                        push_unique(&mut out, target_exe);
                    }
                } else {
                    if let Some(norm) = normalize_known_folder(&p, folders) {
                        push_unique(&mut out, &norm);
                    }
                    push_unique(&mut out, &p);
                }
            }
        }
    }
    if exe.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe")) {
        push_unique(&mut out, "Microsoft.Windows.Explorer");
    }
    if let Some(norm) = normalize_known_folder(exe, folders) {
        push_unique(&mut out, &norm);
    }
    push_unique(&mut out, exe);
    out
}

pub(super) fn known_folder_table() -> Vec<(String, &'static str)> {
    let list: [(&GUID, &str); 8] = [
        (&FOLDERID_System, "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"),
        (&FOLDERID_SystemX86, "{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}"),
        (&FOLDERID_Windows, "{F38BF404-1D43-42F2-9305-67DE0B28FC23}"),
        (&FOLDERID_ProgramFilesX64, "{6D809377-6AF0-444B-8957-A3773F02200E}"),
        (&FOLDERID_ProgramFilesX86, "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}"),
        (&FOLDERID_UserProgramFiles, "{5CD7AEE2-2219-4A67-B85D-6C9CE15660CB}"),
        (&FOLDERID_LocalAppData, "{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}"),
        (&FOLDERID_RoamingAppData, "{3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}"),
    ];
    list.into_iter().filter_map(|(id, guid)| known_path(id).map(|p| (p, guid))).collect()
}

fn known_path(id: &GUID) -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    }
}

/// Looks for a Start Menu shortcut targeting `exe` and returns its AppID if set.
pub(super) fn start_menu_aumid(exe: &str, deadline: Instant) -> Option<String> {
    if exe.is_empty() || Instant::now() >= deadline {
        return None;
    }
    let mut stack = Vec::new();
    for var in ["APPDATA", "ProgramData"] {
        if let Some(root) = std::env::var_os(var) {
            stack.push(PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
    }
    let mut scanned = 0usize;
    while let Some(dir) = stack.pop() {
        if Instant::now() >= deadline {
            return None;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            if scanned >= 256 || Instant::now() >= deadline {
                return None;
            }
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                scanned += 1;
                let s = path.to_string_lossy();
                if let Some((target, aumid)) = read_lnk_aumid(&s)
                    && target.eq_ignore_ascii_case(exe)
                {
                    return Some(aumid);
                }
            }
        }
    }
    None
}

fn read_lnk_aumid(path: &str) -> Option<(String, String)> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let target = c_wide(&buf);
        if target.is_empty() {
            return None;
        }
        let store: IPropertyStore = link.cast().ok()?;
        let v = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        let aumid = v.to_string();
        (!aumid.is_empty()).then_some((target, aumid))
    }
}

pub(in crate::taskbar) fn resolve_indirect_string(s: &str) -> String {
    let trimmed = s.trim();
    if !trimmed.starts_with('@') {
        return trimmed.to_string();
    }
    let mut buf = [0u16; 512];
    let ok = unsafe { SHLoadIndirectString(&HSTRING::from(trimmed), &mut buf, None) }.is_ok();
    if ok {
        let out = c_wide(&buf);
        if !out.is_empty() {
            return out;
        }
    }
    trimmed.to_string()
}

pub(in crate::taskbar) fn expand_env(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if !name.is_empty()
                && let Ok(val) = std::env::var(name)
            {
                out.push_str(&val);
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push('%');
        rest = after;
    }
    out.push_str(rest);
    out
}

pub(super) fn c_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}
