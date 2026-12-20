//! Windows Virtual Desktop enumeration (registry-backed) and switching.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LEFT, VK_RIGHT, VK_TAB};
use windows::core::{HSTRING, PCWSTR, w};

use crate::controls::system::{VK_LWIN, send_keys};
use crate::i18n::trf;

const VD_ROOT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
const VD_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");

/// Current Virtual Desktop state across Windows 10/11 builds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceState {
    pub count: usize,
    pub current: usize,
    pub names: Vec<String>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self { count: 1, current: 0, names: vec![trf("Desktop {}", &[&1usize])] }
    }
}

/// Splits raw `VirtualDesktopIDs` (`REG_BINARY`) into 16-byte GUID blocks.
pub fn parse_guids(bytes: &[u8]) -> Vec<[u8; 16]> {
    bytes.chunks_exact(16).map(|c| c.try_into().unwrap_or([0; 16])).collect()
}

/// Formats a Windows binary GUID into uppercase `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub fn format_guid(g: &[u8; 16]) -> String {
    let d1 = u32::from_le_bytes([g[0], g[1], g[2], g[3]]);
    let d2 = u16::from_le_bytes([g[4], g[5]]);
    let d3 = u16::from_le_bytes([g[6], g[7]]);
    format!(
        "{{{d1:08X}-{d2:04X}-{d3:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15]
    )
}

fn read_reg_binary(key: PCWSTR, name: PCWSTR) -> Vec<u8> {
    let mut len = 0u32;
    if unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_BINARY, None, None, Some(&mut len)) } != ERROR_SUCCESS || len == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u8; len as usize];
    if unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) } != ERROR_SUCCESS {
        return Vec::new();
    }
    buf.truncate(len as usize);
    buf
}

fn desktop_custom_name(guid: &[u8; 16]) -> Option<String> {
    let sub = format!("{VD_ROOT}\\Desktops\\{}", format_guid(guid));
    let mut len = 0u32;
    if unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(&sub), w!("Name"), RRF_RT_REG_SZ, None, None, Some(&mut len)) } != ERROR_SUCCESS || len < 4 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize / 2) + 1];
    if unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(&sub), w!("Name"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) } != ERROR_SUCCESS {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let name = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// Reads active Virtual Desktop count, selected index (`0`-based), and desktop names.
pub fn read() -> WorkspaceState {
    let ids = parse_guids(&read_reg_binary(VD_KEY, w!("VirtualDesktopIDs")));
    if ids.is_empty() {
        return WorkspaceState::default();
    }
    let cur_bytes = read_reg_binary(VD_KEY, w!("CurrentVirtualDesktop"));
    let current = parse_guids(&cur_bytes)
        .first()
        .and_then(|g| ids.iter().position(|x| x == g))
        .unwrap_or(0);
    let names = ids
        .iter()
        .enumerate()
        .map(|(i, g)| desktop_custom_name(g).unwrap_or_else(|| trf("Desktop {}", &[&(i + 1)])))
        .collect();
    WorkspaceState { count: ids.len(), current, names }
}

/// Switches sequentially from `current` desktop to `target` via Windows' native shortcut.
pub fn switch_to(current: usize, target: usize) {
    if target == current {
        return;
    }
    let (steps, key) = if target > current {
        (target - current, VK_RIGHT.0)
    } else {
        (current - target, VK_LEFT.0)
    };
    for _ in 0..steps.min(16) {
        send_keys(&[VK_LWIN, VK_CONTROL.0, key]);
    }
}

/// Creates a new Virtual Desktop and switches to it.
pub fn create_desktop() {
    send_keys(&[VK_LWIN, VK_CONTROL.0, b'D' as u16]);
}

/// Opens Windows Task View (`Win+Tab`).
pub fn open_task_view() {
    send_keys(&[VK_LWIN, VK_TAB.0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_16_byte_guids_and_formats_standard_braced_hex() {
        let raw = [
            0x18, 0x31, 0x09, 0x52, 0xB0, 0xE5, 0xB6, 0x40, 0xB4, 0x68, 0xEB, 0xAD, 0x47, 0xEE, 0xA6, 0xEF,
            0x05, 0xD7, 0x27, 0xCA, 0xEF, 0x52, 0x2F, 0x41, 0x9F, 0x4B, 0x8B, 0x5F, 0x12, 0x0D, 0x50, 0x67,
            0xFF, 0xEE,
        ];
        let parsed = parse_guids(&raw);
        assert_eq!(parsed.len(), 2);
        assert_eq!(format_guid(&parsed[0]), "{52093118-E5B0-40B6-B468-EBAD47EEA6EF}");
        assert_eq!(format_guid(&parsed[1]), "{CA27D705-52EF-412F-9F4B-8B5F120D5067}");
    }
}
