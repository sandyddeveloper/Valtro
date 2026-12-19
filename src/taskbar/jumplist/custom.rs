//! Parsing binary `.customDestinations-ms` files.

use std::time::Instant;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistStream, IStream, STREAM_SEEK_CUR};
use windows::Win32::UI::Shell::{IShellLinkW, SHCreateMemStream, ShellLink};
use windows::core::Interface;

use super::destlist::{read_u16, read_u32, utf16_slice};
use super::resolve::resolve_indirect_string;
use super::shell::extract_shell_link;
use super::{CustomCategory, JumpItem, KnownCategory, LOAD_BUDGET, MAX_FILE_BYTES};
use crate::log;

/// Category separator at the end of each block in `.customDestinations-ms`.
pub(super) const CUSTOM_FOOTER: u32 = 0xBABF_FBAB;
const CUSTOM_VERSION: u32 = 2;
const SHELL_LINK_CLSID: [u8; 16] = [0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46];

/// Parses a `.customDestinations-ms` binary buffer.
pub fn parse_custom_destinations(bytes: &[u8]) -> Option<Vec<CustomCategory>> {
    parse_custom_destinations_until(bytes, Instant::now() + LOAD_BUDGET)
}

pub(super) fn parse_custom_destinations_until(bytes: &[u8], deadline: Instant) -> Option<Vec<CustomCategory>> {
    if bytes.len() < 12 || bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let version = read_u32(bytes, 0)?;
    if version != CUSTOM_VERSION {
        log::debug(&format!("taskbar: unexpected customDestinations version {version}"));
        return None;
    }
    let cat_count = read_u32(bytes, 4)? as usize;
    let mut pos = 12usize;
    let mut out = Vec::with_capacity(cat_count.min(16));

    for _ in 0..cat_count.min(16) {
        if Instant::now() >= deadline {
            break;
        }
        let cat_type = read_u32(bytes, pos)?;
        pos += 4;
        match cat_type {
            0 => {
                let chars = read_u16(bytes, pos)? as usize;
                pos += 2;
                let str_end = pos.checked_add(chars.checked_mul(2)?)?;
                if str_end > bytes.len() {
                    break;
                }
                let title = resolve_indirect_string(&utf16_slice(&bytes[pos..str_end]));
                pos = str_end;
                let Some((items, next)) = read_link_batch(bytes, pos, deadline) else {
                    out.push(CustomCategory::Named { title, items: Vec::new() });
                    return Some(out);
                };
                pos = next;
                out.push(CustomCategory::Named { title, items });
            }
            1 => {
                let id = read_u32(bytes, pos)?;
                pos += 4;
                match id {
                    1 => out.push(CustomCategory::Known(KnownCategory::Frequent)),
                    2 => out.push(CustomCategory::Known(KnownCategory::Recent)),
                    _ => {}
                }
            }
            2 => {
                let Some((items, next)) = read_link_batch(bytes, pos, deadline) else {
                    return Some(out);
                };
                pos = next;
                out.push(CustomCategory::Tasks(items));
            }
            _ => break,
        }
        if read_u32(bytes, pos) == Some(CUSTOM_FOOTER) {
            pos += 4;
        }
    }
    Some(out)
}

fn read_link_batch(bytes: &[u8], mut pos: usize, deadline: Instant) -> Option<(Vec<JumpItem>, usize)> {
    let item_count = read_u32(bytes, pos)? as usize;
    pos += 4;
    let mut items = Vec::new();
    for _ in 0..item_count.min(32) {
        if Instant::now() >= deadline {
            return None;
        }
        let (item, next) = read_custom_shell_link(bytes, pos)?;
        pos = next;
        if let Some(it) = item {
            items.push(it);
        }
    }
    Some((items, pos))
}

fn read_custom_shell_link(bytes: &[u8], pos: usize) -> Option<(Option<JumpItem>, usize)> {
    let clsid_end = pos.checked_add(16)?;
    let clsid = bytes.get(pos..clsid_end)?;
    if clsid != SHELL_LINK_CLSID {
        return None;
    }
    let rest = bytes.get(clsid_end..)?;
    unsafe {
        let stream: IStream = SHCreateMemStream(Some(rest))?;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistStream>().ok()?.Load(&stream).ok()?;
        let mut consumed = 0u64;
        stream.Seek(0, STREAM_SEEK_CUR, Some(&mut consumed)).ok()?;
        let len = consumed as usize;
        let next = clsid_end.checked_add(len)?;
        if len == 0 || next > bytes.len() {
            return None;
        }
        let link_bytes = rest[..len].to_vec();
        Some((extract_shell_link(&link, None, &link_bytes), next))
    }
}
