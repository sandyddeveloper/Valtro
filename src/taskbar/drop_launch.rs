//! Helpers for classifying, validating, quoting, and launching dropped files on the dock.

use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, ILCreateFromPathW, ILFree, SEE_MASK_FLAG_NO_UI,
    SHCreateShellItemArrayFromIDLists, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, Result, w};

use super::bar::BarHit;

/// Outcome when dragging or dropping files onto a dock region.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum DropTargetKind {
    App(usize),
    Pin,
    Shelf,
    Phone,
    None,
}

pub(super) fn classify_drop(hit: Option<BarHit>, has_files: bool, can_pin: bool, phone_connected: bool) -> DropTargetKind {
    if !has_files {
        return DropTargetKind::None;
    }
    match hit {
        Some(BarHit::Task(g)) => DropTargetKind::App(g),
        Some(
            BarHit::Chevron
            | BarHit::Tray(_)
            | BarHit::Mic
            | BarHit::Lang
            | BarHit::Net
            | BarHit::Sound
            | BarHit::Quick
            | BarHit::Battery
            | BarHit::Clock,
        ) if phone_connected => DropTargetKind::Phone,
        Some(BarHit::Start | BarHit::Apps | BarHit::Workspaces | BarHit::More) | None if can_pin => DropTargetKind::Pin,
        _ => DropTargetKind::Shelf,
    }
}

/// One command-line argument, quoted the way Windows programs read it.
pub(super) fn quoted(path: &str) -> String {
    let slashes = path.len() - path.trim_end_matches('\\').len();
    format!("\"{path}{}\"", "\\".repeat(slashes))
}

/// Only whole paths go on a command line: never a switch, a quote or a
/// control character.
pub(super) fn sound(path: &str) -> bool {
    let whole = path.starts_with(r"\\") || path.as_bytes().get(1..3) == Some(&b":\\"[..]);
    whole && !path.chars().any(|c| c.is_control() || c == '"')
}

/// The programs and shortcuts among `files`, which can be pinned.
pub(super) fn pinnable(files: &[String]) -> impl Iterator<Item = &String> {
    files.iter().filter(|f| {
        let f = f.to_lowercase();
        f.ends_with(".exe") || f.ends_with(".lnk")
    })
}

/// Opens `files` with a program (or a shortcut to one).
pub(super) fn open_with_program(program: &str, files: &[String]) -> bool {
    let args: Vec<String> = files.iter().map(|f| quoted(f)).collect();
    let (file, args) = (HSTRING::from(program), HSTRING::from(args.join(" ")));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

/// Opens `files` with a packaged (Store) app.
pub(super) fn open_with_app(id: &str, files: &[String]) -> Result<()> {
    unsafe {
        let lists: Vec<_> = files.iter().map(|f| ILCreateFromPathW(&HSTRING::from(f.as_str()))).collect();
        let real: Vec<*const ITEMIDLIST> = lists.iter().map(|p| *p as *const ITEMIDLIST).filter(|p| !p.is_null()).collect();
        let opened = SHCreateShellItemArrayFromIDLists(&real).and_then(|items| {
            let m: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
            m.ActivateForFile(&HSTRING::from(id), &items, w!("open")).map(|_| ())
        });
        lists.into_iter().for_each(|p| ILFree(Some(p as *const _)));
        opened
    }
}
