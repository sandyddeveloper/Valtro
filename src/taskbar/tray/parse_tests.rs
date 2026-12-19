//! Tests for `Shell_NotifyIcon` payload parsing and builders.

use super::*;

/// A payload as `Shell_NotifyIcon` sends it, cut to `8 + cb_size`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn nid(
    op: u32,
    cb_size: u32,
    flags: u32,
    hwnd: u32,
    uid: u32,
    cb: u32,
    icon: u32,
    tip: &str,
    state: u32,
    mask: u32,
    version: u32,
    guid: Option<u128>,
) -> Vec<u8> {
    let mut b = vec![0u8; 8 + 956];
    let put = |b: &mut Vec<u8>, off: usize, v: u32| b[8 + off..8 + off + 4].copy_from_slice(&v.to_le_bytes());
    b[0..4].copy_from_slice(&TRAY_SIGNATURE.to_le_bytes());
    b[4..8].copy_from_slice(&op.to_le_bytes());
    put(&mut b, 0, cb_size);
    put(&mut b, 4, hwnd);
    put(&mut b, 8, uid);
    put(&mut b, 12, flags | if guid.is_some() { NIF_GUID } else { 0 });
    put(&mut b, 16, cb);
    put(&mut b, 20, icon);
    for (i, u) in tip.encode_utf16().take(127).enumerate() {
        b[8 + 24 + i * 2..8 + 26 + i * 2].copy_from_slice(&u.to_le_bytes());
    }
    put(&mut b, 280, state);
    put(&mut b, 284, mask);
    put(&mut b, 800, version);
    if let Some(g) = guid {
        b[8 + 936..8 + 952].copy_from_slice(&g.to_le_bytes());
    }
    b.truncate(8 + cb_size as usize);
    b
}

#[test]
fn an_icon_query_reads_back() {
    let q = icon_query(2, 0xFFFF_0001, 7);
    assert_eq!((q.len(), parse_icon_query(&q)), (40, Some((2, TrayId::Window(0xFFFF_0001, 7)))));
}

#[test]
fn parse_reads_an_add_with_tip_icon_and_callback() {
    let m = parse_tray(&nid(0, 956, 1 | 2 | 4, 0x1234, 7, 0x8001, 0x99, "Hi", 0, 0, 0, None)).unwrap();
    assert_eq!((m.op, m.hwnd, m.uid, m.callback, m.icon, m.tip.as_str(), m.guid), (0, 0x1234, 7, 0x8001, 0x99, "Hi", None));
}

#[test]
fn parse_accepts_v1_sized_data() {
    let m = parse_tray(&nid(0, 152, 4, 1, 2, 0, 0, "Old app tip", 1, 1, 4, Some(5))).unwrap();
    assert_eq!((m.tip.as_str(), m.state, m.version, m.guid), ("Old app tip", 0, 0, None));
}

#[test]
fn parse_rejects_a_wrong_signature() {
    let mut b = nid(0, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, None);
    b[0] = 0;
    assert!(parse_tray(&b).is_none());
}

#[test]
fn parse_rejects_a_payload_too_short_for_the_icon() {
    let b = nid(0, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, None);
    assert!(parse_tray(&b[..8 + 23]).is_none());
    assert!(parse_tray(&b[..8 + 24]).is_some());
}

#[test]
fn parse_reads_a_guid_only_under_its_flag() {
    let m = parse_tray(&nid(1, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, Some(0xABCD))).unwrap();
    assert_eq!((m.guid, m.id()), (Some(0xABCD), TrayId::Guid(0xABCD)));
    let mut b = nid(1, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, Some(0xABCD));
    b[8 + 12] &= !(NIF_GUID as u8);
    assert_eq!(parse_tray(&b).unwrap().id(), TrayId::Window(1, 1));
}

fn query(msg: u32, hwnd: u32, uid: u32, guid: u128) -> Vec<u8> {
    let mut b = Vec::new();
    // As Windows 11 sends it: 4 bytes of padding before the window.
    for v in [TRAY_SIGNATURE, msg, 32, 0, hwnd, uid] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&guid.to_le_bytes());
    b
}

#[test]
fn icon_query_reads_message_and_identity() {
    assert_eq!(parse_icon_query(&query(2, 5, 6, 0)), Some((2, TrayId::Window(5, 6))));
    assert_eq!(parse_icon_query(&query(1, 5, 6, 9)), Some((1, TrayId::Guid(9))));
    assert_eq!(parse_icon_query(&query(1, 5, 6, 9)[..20]), None);
}
