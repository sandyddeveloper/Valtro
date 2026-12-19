//! Launching Jump List items and loading their shell/file icons.

use std::path::Path;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, GetDriveTypeW};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, IPersistStream};
use windows::Win32::UI::Shell::{
    AO_NONE, ApplicationActivationManager, CMF_DEFAULTONLY, CMINVOKECOMMANDINFO, ExtractIconExW, IApplicationActivationManager, IContextMenu,
    IShellLinkW, SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST, SHCreateMemStream, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_PIDL, SHGFI_SMALLICON,
    SHGetFileInfoW, SHELLEXECUTEINFOW, ShellExecuteExW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CreatePopupMenu, DestroyIcon, DestroyMenu, GET_MENU_DEFAULT_ITEM_FLAGS, GetMenuDefaultItem, HICON, SW_SHOWNORMAL,
};
use windows::core::{HSTRING, Interface, PCSTR, PCWSTR};

use super::{JumpAction, JumpItem};
use crate::render::device::RenderDevice;
use crate::taskbar::icons;

/// Whether `path` is on one of this PC's own drives. One on the network can
/// take seconds to answer, and the dock would stand still meanwhile.
pub(super) fn on_this_pc(path: &str) -> bool {
    let mut c = path.chars();
    let (Some(d), Some(':')) = (c.next().filter(char::is_ascii_alphabetic), c.next()) else {
        return !path.starts_with(['\\', '/']);
    };
    const DRIVE_REMOTE: u32 = 4;
    unsafe { GetDriveTypeW(&HSTRING::from(format!("{d}:\\"))) != DRIVE_REMOTE }
}

/// Launches a Jump List item through its serialized `IShellLinkW`, shell PIDL,
/// or packaged UWP app activation manager — never by passing raw command lines.
pub fn launch_item(action: &JumpAction) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        match action {
            JumpAction::Uwp { aumid, args } => {
                if let Ok(mgr) = CoCreateInstance::<_, IApplicationActivationManager>(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER) {
                    return mgr.ActivateApplication(&HSTRING::from(aumid), &HSTRING::from(args), AO_NONE).is_ok();
                }
                false
            }
            JumpAction::Pidl(pidl) => invoke_pidl(pidl),
            JumpAction::ShellLink(bytes) => invoke_shell_link(bytes),
        }
    }
}

unsafe fn invoke_pidl(pidl: &[u8]) -> bool {
    if pidl.is_empty() {
        return false;
    }
    let mut buf = vec![0u16; pidl.len() / 2 + 2];
    unsafe { std::ptr::copy_nonoverlapping(pidl.as_ptr(), buf.as_mut_ptr().cast::<u8>(), pidl.len()) };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI,
        lpIDList: buf.as_mut_ptr().cast(),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

unsafe fn invoke_shell_link(bytes: &[u8]) -> bool {
    unsafe {
        let Some(stream) = SHCreateMemStream(Some(bytes)) else { return false };
        let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return false };
        if link.cast::<IPersistStream>().and_then(|p| p.Load(&stream)).is_err() {
            return false;
        }
        let Ok(cm) = link.cast::<IContextMenu>() else { return false };
        let Ok(hmenu) = CreatePopupMenu() else { return false };
        let ok = if cm.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_DEFAULTONLY).is_ok() {
            let def = GetMenuDefaultItem(hmenu, 0, GET_MENU_DEFAULT_ITEM_FLAGS(0));
            let cmd = if def != u32::MAX && def >= 1 { def - 1 } else { 0 };
            let info = CMINVOKECOMMANDINFO {
                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                fMask: SEE_MASK_FLAG_NO_UI,
                lpVerb: PCSTR(cmd as usize as *const u8),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            cm.InvokeCommand(&info).is_ok()
        } else {
            false
        };
        let _ = DestroyMenu(hmenu);
        ok
    }
}

/// Loads a `px`-sized bitmap icon for a Jump List item, returning `None` if unavailable
/// so the caller can fall back to the app's own icon instead of a blank page icon.
pub fn load_item_icon(dev: &RenderDevice, item: &JumpItem, px: i32) -> Option<ID2D1Bitmap1> {
    let icon_path = item.icon_location.as_ref().map(|(p, _)| p);
    if icon_path.into_iter().chain(&item.icon_target).any(|p| !on_this_pc(p)) {
        return None;
    }
    if let Some((path, index)) = &item.icon_location {
        let ext = Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("");
        if matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp") {
            return icons::image_file_bitmap(dev, path, px).ok();
        }
        return icon_from_location(dev, path, *index, px);
    }
    if matches!(item.action, JumpAction::Uwp { .. }) {
        return None;
    }
    if let Some(target) = &item.icon_target
        && Path::new(target).exists()
    {
        if let Ok(bmp) = icons::shell_icon(dev, target, px) {
            return Some(bmp);
        }
        if let Some(bmp) = icon_from_shell_file(dev, target, px) {
            return Some(bmp);
        }
    }
    let pidl_for_icon = item.icon_pidl.as_deref().or_else(|| match &item.action {
        JumpAction::Pidl(p) => Some(p.as_slice()),
        _ => None,
    });
    if let Some(pidl) = pidl_for_icon {
        if let Ok(bmp) = icons::pidl_icon(dev, pidl, px) {
            return Some(bmp);
        }
        if let Some(bmp) = icon_from_pidl(dev, pidl, px) {
            return Some(bmp);
        }
    }
    None
}

fn icon_from_location(dev: &RenderDevice, path: &str, index: i32, px: i32) -> Option<ID2D1Bitmap1> {
    unsafe {
        let (mut large, mut small) = (HICON::default(), HICON::default());
        let want_large = px > 20;
        let got = ExtractIconExW(&HSTRING::from(path), index, want_large.then_some(&mut large), (!want_large).then_some(&mut small), 1);
        let hicon = if want_large { large } else { small };
        if got == 0 || got == u32::MAX || hicon.is_invalid() {
            if !large.is_invalid() {
                let _ = DestroyIcon(large);
            }
            if !small.is_invalid() {
                let _ = DestroyIcon(small);
            }
            return None;
        }
        let bmp = icons::hicon_bitmap(dev, hicon, px).ok();
        let _ = DestroyIcon(hicon);
        bmp
    }
}

fn icon_from_shell_file(dev: &RenderDevice, target: &str, px: i32) -> Option<ID2D1Bitmap1> {
    unsafe {
        let mut info = SHFILEINFOW::default();
        let size_flag = if px > 20 { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
        let ok = SHGetFileInfoW(&HSTRING::from(target), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | size_flag);
        if ok == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let bmp = icons::hicon_bitmap(dev, info.hIcon, px).ok();
        let _ = DestroyIcon(info.hIcon);
        bmp
    }
}

fn icon_from_pidl(dev: &RenderDevice, pidl: &[u8], px: i32) -> Option<ID2D1Bitmap1> {
    unsafe {
        let mut buf = vec![0u16; pidl.len() / 2 + 2];
        std::ptr::copy_nonoverlapping(pidl.as_ptr(), buf.as_mut_ptr().cast::<u8>(), pidl.len());
        let mut info = SHFILEINFOW::default();
        let size_flag = if px > 20 { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
        let ok = SHGetFileInfoW(PCWSTR(buf.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_PIDL | SHGFI_ICON | size_flag);
        if ok == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let bmp = icons::hicon_bitmap(dev, info.hIcon, px).ok();
        let _ = DestroyIcon(info.hIcon);
        bmp
    }
}
