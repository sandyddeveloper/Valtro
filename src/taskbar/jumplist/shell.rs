//! Reading COM `IApplicationDocumentLists`, `IShellItem`, and `IShellLinkW`
//! entries into Jump List items.

use std::path::Path;
use std::time::Instant;

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToBoolean};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistStream, IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, IObjectArray};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    APPDOCLISTTYPE, ApplicationDocumentLists, IApplicationDocumentLists, ILGetSize, IShellItem, IShellLinkW, SHCreateItemFromIDList,
    SHCreateMemStream, SHGetIDListFromObject, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
};
use windows::core::{GUID, HSTRING, Interface};

use super::resolve::{c_wide, expand_env, resolve_indirect_string};
use super::uwp::resolve_uwp_logo;
use super::{JumpAction, JumpItem, MAX_FILE_BYTES, MAX_KNOWN_ITEMS, clean_item_label, is_raw_uri};
use crate::taskbar::winwatch::PKEY_APP_USER_MODEL_ID;

const PKEY_TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };
const PKEY_IS_DEST_LIST_SEPARATOR: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 6 };
const PKEY_ACTIVATION_CONTEXT: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 20 };
const PKEY_DEST_LIST_LOGO_URI: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 29 };
const PKEY_LINK_ARGUMENTS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };

/// Queries Windows' documented `IApplicationDocumentLists` for Recent or Frequent items.
pub(super) fn query_doc_list(app_id: &str, list_type: APPDOCLISTTYPE, deadline: Instant) -> Vec<JumpItem> {
    if app_id.is_empty() || Instant::now() >= deadline {
        return Vec::new();
    }
    unsafe {
        let Ok(docs) = CoCreateInstance::<_, IApplicationDocumentLists>(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER) else {
            return Vec::new();
        };
        if docs.SetAppID(&HSTRING::from(app_id)).is_err() {
            return Vec::new();
        }
        let Ok(arr) = docs.GetList::<IObjectArray>(list_type, (MAX_KNOWN_ITEMS * 2) as u32) else {
            return Vec::new();
        };
        let count = arr.GetCount().unwrap_or(0).min((MAX_KNOWN_ITEMS * 2) as u32);
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            if Instant::now() >= deadline {
                break;
            }
            if let Ok(item) = arr.GetAt::<IShellItem>(i) {
                if let Some(ji) = item_from_shell_item(&item) {
                    out.push(ji);
                }
            } else if let Ok(link) = arr.GetAt::<IShellLinkW>(i)
                && let Some(bytes) = serialize_shell_link(&link)
                && let Some(ji) = extract_shell_link(&link, None, &bytes)
            {
                out.push(ji);
            }
        }
        out
    }
}

unsafe fn item_from_shell_item(item: &IShellItem) -> Option<JumpItem> {
    let raw = unsafe {
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s?
    };
    let label = clean_item_label(&raw);
    if label.is_empty() || is_raw_uri(&label) {
        return None;
    }
    let pidl = unsafe {
        let idlist = SHGetIDListFromObject(item).ok()?;
        let bytes = copy_pidl_bytes(idlist);
        CoTaskMemFree(Some(idlist.cast()));
        bytes
    };
    if pidl.is_empty() {
        return None;
    }
    let icon_target = unsafe {
        item.GetDisplayName(SIGDN_FILESYSPATH).ok().and_then(|p| {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.filter(|s| !s.is_empty())
        })
    };
    Some(JumpItem { label, icon_location: None, icon_target, icon_pidl: None, action: JumpAction::Pidl(pidl) })
}

fn serialize_shell_link(link: &IShellLinkW) -> Option<Vec<u8>> {
    unsafe {
        let stream = SHCreateMemStream(None)?;
        link.cast::<IPersistStream>().ok()?.Save(&stream, false).ok()?;
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        read_stream_all(&stream)
    }
}

pub(super) unsafe fn read_stream_all(stream: &IStream) -> Option<Vec<u8>> {
    let mut stat = STATSTG::default();
    unsafe { stream.Stat(&mut stat, STATFLAG_NONAME).ok()? };
    let size = usize::try_from(stat.cbSize).ok()?.min(MAX_FILE_BYTES as usize);
    let mut buf = vec![0u8; size];
    let mut read = 0u32;
    if unsafe { stream.Read(buf.as_mut_ptr().cast(), size as u32, Some(&mut read)) }.is_err() {
        return None;
    }
    buf.truncate(read as usize);
    Some(buf)
}

pub(super) unsafe fn extract_shell_link(link: &IShellLinkW, fallback_label: Option<&str>, link_bytes: &[u8]) -> Option<JumpItem> {
    if let Ok(store) = link.cast::<IPropertyStore>()
        && let Ok(sep) = unsafe { store.GetValue(&PKEY_IS_DEST_LIST_SEPARATOR) }
        && unsafe { PropVariantToBoolean(&sep) }.is_ok_and(|b| b.as_bool())
    {
        return None;
    }

    let mut buf = [0u16; 1024];
    let mut target = if unsafe { link.GetPath(&mut buf, std::ptr::null_mut(), 0) }.is_ok() { c_wide(&buf) } else { String::new() };
    buf.fill(0);
    let mut args = if unsafe { link.GetArguments(&mut buf) }.is_ok() { c_wide(&buf) } else { String::new() };
    buf.fill(0);
    let desc = if unsafe { link.GetDescription(&mut buf) }.is_ok() { c_wide(&buf) } else { String::new() };
    buf.fill(0);
    let mut icon_idx = 0i32;
    let mut icon_location = if unsafe { link.GetIconLocation(&mut buf, &mut icon_idx) }.is_ok() {
        let p = expand_env(&c_wide(&buf));
        (!p.is_empty()).then_some((p, icon_idx))
    } else {
        None
    };

    let pidl = unsafe {
        match link.GetIDList() {
            Ok(idlist) if !idlist.is_null() => {
                let bytes = copy_pidl_bytes(idlist);
                CoTaskMemFree(Some(idlist.cast()));
                bytes
            }
            _ => Vec::new(),
        }
    };

    let store = link.cast::<IPropertyStore>().ok();
    let prop = |key: &PROPERTYKEY| -> String {
        store.as_ref().and_then(|s| unsafe { s.GetValue(key) }.ok()).map(|v| prop_string(&v)).unwrap_or_default()
    };

    let title_prop = prop(&PKEY_TITLE);
    let aumid = {
        let id = prop(&PKEY_APP_USER_MODEL_ID);
        if id.contains('!') { id } else { String::new() }
    };
    if !aumid.is_empty() {
        target.clear();
        if args.is_empty() {
            let ctx = prop(&PKEY_ACTIVATION_CONTEXT);
            args = if !ctx.is_empty() { ctx } else { prop(&PKEY_LINK_ARGUMENTS) };
        }
        if icon_location.is_none()
            && let Some(resolved) = resolve_uwp_logo(&prop(&PKEY_DEST_LIST_LOGO_URI), &aumid)
        {
            icon_location = Some((resolved, 0));
        }
    }

    let pidl_name = (!pidl.is_empty() && aumid.is_empty()).then(|| pidl_display_name(&pidl)).flatten();
    let usable_fallback = fallback_label.filter(|s| !is_raw_uri(s)).unwrap_or("");

    let label = [title_prop.as_str(), desc.as_str(), pidl_name.as_deref().unwrap_or(""), usable_fallback]
        .into_iter()
        .find(|s| !s.trim().is_empty())
        .map(resolve_indirect_string)
        .map(|s| clean_item_label(&s))
        .filter(|s| !s.is_empty() && !is_raw_uri(s))
        .or_else(|| Path::new(&target).file_name().and_then(|n| n.to_str()).map(|s| s.to_string()).filter(|s| !s.is_empty() && !is_raw_uri(s)))
        .unwrap_or_default();

    if label.is_empty() {
        return None;
    }

    let (action, icon_pidl) = if !aumid.is_empty() {
        (JumpAction::Uwp { aumid, args }, None)
    } else if !link_bytes.is_empty() {
        (JumpAction::ShellLink(link_bytes.to_vec()), (!pidl.is_empty()).then_some(pidl))
    } else if !pidl.is_empty() {
        (JumpAction::Pidl(pidl), None)
    } else {
        return None;
    };

    Some(JumpItem { label, icon_location, icon_target: (!target.is_empty()).then_some(target), icon_pidl, action })
}

unsafe fn copy_pidl_bytes(idlist: *const ITEMIDLIST) -> Vec<u8> {
    if idlist.is_null() {
        return Vec::new();
    }
    let sz = unsafe { ILGetSize(Some(idlist)) } as usize;
    if sz > 0 && sz <= 64 * 1024 { unsafe { std::slice::from_raw_parts(idlist.cast::<u8>(), sz) }.to_vec() } else { Vec::new() }
}

fn pidl_display_name(pidl: &[u8]) -> Option<String> {
    let mut buf = vec![0u16; pidl.len() / 2 + 2];
    unsafe {
        std::ptr::copy_nonoverlapping(pidl.as_ptr(), buf.as_mut_ptr().cast::<u8>(), pidl.len());
        let item: IShellItem = SHCreateItemFromIDList(buf.as_ptr().cast::<ITEMIDLIST>()).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.trim().is_empty() && !is_raw_uri(s))
    }
}

fn prop_string(v: &PROPVARIANT) -> String {
    v.to_string()
}
