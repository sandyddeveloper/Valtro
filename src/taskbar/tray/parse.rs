//! What `Shell_NotifyIcon` sends the taskbar, as it arrives in
//! `WM_COPYDATA`: a signature, the operation, then a `NOTIFYICONDATAW` in
//! its 32-bit layout (handles are 32 bits wide whatever the app's bitness).

#[cfg(test)]
#[path = "parse_tests.rs"]
pub(crate) mod tests;

pub const TRAY_SIGNATURE: u32 = 0x3475_3423;

pub const NIM_ADD: u32 = 0;
pub const NIM_MODIFY: u32 = 1;
pub const NIM_DELETE: u32 = 2;
pub const NIM_SETFOCUS: u32 = 3;
pub const NIM_SETVERSION: u32 = 4;

pub const NIF_MESSAGE: u32 = 0x1;
pub const NIF_ICON: u32 = 0x2;
pub const NIF_TIP: u32 = 0x4;
pub const NIF_STATE: u32 = 0x8;
pub const NIF_GUID: u32 = 0x20;

pub const NIS_HIDDEN: u32 = 0x1;

/// One `Shell_NotifyIcon` call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayMsg {
    pub op: u32,
    pub flags: u32,
    pub hwnd: u32,
    pub uid: u32,
    pub callback: u32,
    pub icon: u32,
    pub tip: String,
    pub state: u32,
    pub state_mask: u32,
    pub version: u32,
    pub guid: Option<u128>,
}

/// Which icon a message is about: its GUID when it has one, else its
/// window and id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrayId {
    Guid(u128),
    Window(u32, u32),
}

impl TrayMsg {
    pub fn id(&self) -> TrayId {
        match self.guid {
            Some(g) => TrayId::Guid(g),
            None => TrayId::Window(self.hwnd, self.uid),
        }
    }
}

/// Parses a `dwData == 1` payload; `None` when it is too short or not
/// signed as one.
pub fn parse_tray(bytes: &[u8]) -> Option<TrayMsg> {
    if bytes.len() < HEADER + OFF_TIP || u32_at(bytes, 0)? != TRAY_SIGNATURE {
        return None;
    }
    let op = u32_at(bytes, 4)?;
    let block = &bytes[HEADER..];
    // Only what both the app's size and the payload cover.
    let size = (u32_at(block, 0)? as usize).min(block.len());
    let nid = &block[..size];
    let field = |off: usize| u32_at(nid, off).unwrap_or(0);
    let flags = field(OFF_FLAGS);
    let guid = if flags & NIF_GUID != 0 { u128_at(nid, OFF_GUID) } else { None };
    Some(TrayMsg {
        op,
        flags,
        hwnd: field(OFF_HWND),
        uid: field(OFF_UID),
        callback: field(OFF_CALLBACK),
        icon: field(OFF_ICON),
        tip: text_at(nid, OFF_TIP, TIP_CHARS),
        state: field(OFF_STATE),
        state_mask: field(OFF_STATE_MASK),
        version: field(OFF_VERSION),
        guid,
    })
}

/// Parses a `dwData == 3` payload (an app asking where its icon is):
/// (what it asks for, which icon).
pub fn parse_icon_query(bytes: &[u8]) -> Option<(u32, TrayId)> {
    // [magic][message][size][padding][window][id][GUID]
    let msg = u32_at(bytes, 4)?;
    let (hwnd, uid) = (u32_at(bytes, 16)?, u32_at(bytes, 20)?);
    let id = match u128_at(bytes, 24) {
        Some(g) if g != 0 => TrayId::Guid(g),
        _ => TrayId::Window(hwnd, uid),
    };
    Some((msg, id))
}

/// The payload `parse_icon_query` reads, asking `what` of one window's icon.
pub fn icon_query(what: u32, hwnd: u32, uid: u32) -> Vec<u8> {
    // The size is NOTIFYICONIDENTIFIER's in 32-bit form; no GUID.
    let head = [TRAY_SIGNATURE, what, 32, 0, hwnd, uid, 0, 0, 0, 0];
    head.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// `[signature][op]` before the icon data.
const HEADER: usize = 8;
const OFF_HWND: usize = 4;
const OFF_UID: usize = 8;
const OFF_FLAGS: usize = 12;
const OFF_CALLBACK: usize = 16;
const OFF_ICON: usize = 20;
const OFF_TIP: usize = 24;
const TIP_CHARS: usize = 128;
const OFF_STATE: usize = 280;
const OFF_STATE_MASK: usize = 284;
const OFF_VERSION: usize = 800;
const OFF_GUID: usize = 936;

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn u128_at(b: &[u8], off: usize) -> Option<u128> {
    Some(u128::from_le_bytes(b.get(off..off + 16)?.try_into().ok()?))
}

/// UTF-16 text of at most `max` characters, up to its terminator or the
/// end of `b`.
fn text_at(b: &[u8], off: usize, max: usize) -> String {
    let units: Vec<u16> = b
        .get(off..)
        .unwrap_or_default()
        .chunks_exact(2)
        .take(max)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}
