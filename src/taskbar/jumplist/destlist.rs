//! Parsing `.automaticDestinations-ms` compound storage and `DestList` streams.

use std::path::Path;
use std::time::Instant;

use windows::Win32::System::Com::StructuredStorage::{IStorage, StgOpenStorage};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistStream, STGM_READ, STGM_SHARE_DENY_WRITE, STGM_SHARE_EXCLUSIVE};
use windows::Win32::UI::Shell::{IShellLinkW, SHCreateMemStream, ShellLink};
use windows::core::{HSTRING, Interface};

use super::shell::{extract_shell_link, read_stream_all};
use super::{DestEntry, JumpItem, MAX_KNOWN_ITEMS, is_raw_uri};

pub(super) fn read_u16(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

pub(super) fn read_u32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_i32(b: &[u8], at: usize) -> Option<i32> {
    let s = b.get(at..at + 4)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at + 8)?;
    Some(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

pub(super) fn utf16_slice(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// Parses the `DestList` stream of an `.automaticDestinations-ms` compound file.
/// Supports Version 1 (Windows 7/8) and Version >= 3 (Windows 10/11, including v6).
pub fn parse_dest_list(bytes: &[u8]) -> Option<Vec<DestEntry>> {
    if bytes.len() < 32 {
        return None;
    }
    let version = read_u32(bytes, 0)?;
    let count = read_u32(bytes, 4)? as usize;
    let mut pos = 32usize;
    let mut out = Vec::with_capacity(count.min(256));
    let prefix = if version <= 1 { 112usize } else { 128usize };
    for _ in 0..count {
        if pos + prefix + 2 > bytes.len() {
            break;
        }
        let entry_id = read_u64(bytes, pos + 88)?;
        let access_bits = read_u32(bytes, pos + 96)?;
        let access_count = f32::from_bits(access_bits).max(0.0) as u32;
        let last_access = read_u64(bytes, pos + 100)?;
        let pin_position = read_i32(bytes, pos + 108)?;
        let chars = read_u16(bytes, pos + prefix)? as usize;
        let str_start = pos + prefix + 2;
        let str_end = str_start.checked_add(chars.checked_mul(2)?)?;
        let next = if version <= 1 {
            str_end
        } else {
            let Some(extra) = read_u32(bytes, str_end).map(|n| n as usize) else { break };
            let Some(end) = str_end.checked_add(4).and_then(|n| n.checked_add(extra)) else { break };
            end
        };
        if next > bytes.len() {
            break;
        }
        let label = utf16_slice(&bytes[str_start..str_end]);
        out.push(DestEntry { entry_id, access_count, last_access, pin_position, label });
        pos = next;
    }
    Some(out)
}

/// Orders `DestList` entries into Pinned (by `pin_position`) and Recent/Frequent.
pub fn split_dest_entries(entries: &[DestEntry]) -> (Vec<&DestEntry>, Vec<&DestEntry>, Vec<&DestEntry>) {
    let mut pinned: Vec<&DestEntry> = entries.iter().filter(|e| e.pin_position >= 0).collect();
    pinned.sort_by_key(|e| e.pin_position);

    let mut recent: Vec<&DestEntry> = entries.iter().filter(|e| e.pin_position < 0).collect();
    recent.sort_by(|a, b| b.last_access.cmp(&a.last_access));

    let mut frequent: Vec<&DestEntry> = entries.iter().filter(|e| e.pin_position < 0).collect();
    frequent.sort_by(|a, b| b.access_count.cmp(&a.access_count).then_with(|| b.last_access.cmp(&a.last_access)));

    (pinned, recent, frequent)
}

pub(super) fn read_automatic_destinations(
    path: &Path,
    need_recent: bool,
    need_frequent: bool,
    deadline: Instant,
) -> Option<(Vec<JumpItem>, Vec<JumpItem>, Vec<JumpItem>)> {
    if Instant::now() >= deadline {
        return None;
    }
    unsafe {
        let stg: IStorage = StgOpenStorage(&HSTRING::from(path), None, STGM_READ | STGM_SHARE_DENY_WRITE, None, 0).ok()?;
        let dest_stream = stg.OpenStream(&HSTRING::from("DestList"), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0).ok()?;
        let dest_bytes = read_stream_all(&dest_stream)?;
        let entries = parse_dest_list(&dest_bytes)?;
        let (pinned_e, recent_e, frequent_e) = split_dest_entries(&entries);

        let load_list = |list: Vec<&DestEntry>, limit: usize| -> Vec<JumpItem> {
            list.into_iter()
                .take_while(|_| Instant::now() < deadline)
                .filter_map(|e| {
                    let name = format!("{:x}", e.entry_id);
                    let stm = stg.OpenStream(&HSTRING::from(&name), None, STGM_READ | STGM_SHARE_EXCLUSIVE, 0).ok()?;
                    let bytes = read_stream_all(&stm)?;
                    let mem = SHCreateMemStream(Some(&bytes))?;
                    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
                    link.cast::<IPersistStream>().ok()?.Load(&mem).ok()?;
                    extract_shell_link(&link, Some(&e.label), &bytes).filter(|it| !is_raw_uri(&it.label))
                })
                .take(limit)
                .collect()
        };

        let pinned = load_list(pinned_e, MAX_KNOWN_ITEMS);
        let recent = if need_recent { load_list(recent_e, MAX_KNOWN_ITEMS * 2) } else { Vec::new() };
        let frequent = if need_frequent { load_list(frequent_e, MAX_KNOWN_ITEMS * 2) } else { Vec::new() };
        Some((pinned, recent, frequent))
    }
}
