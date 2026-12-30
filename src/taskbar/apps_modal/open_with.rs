//! Context-aware "Open With" system app discovery, file/folder type sensing,
//! Windows native `OpenAs_RunDLL` fallback, and glass popover rendering.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::HSTRING;

use super::open_with_ui::{load_pinned_apps, pin_key_for};
use crate::i18n::tr;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppKind {
    Explorer,
    VsCode,
    Antigravity,
    Claude,
    Cursor,
    Terminal,
    Vlc,
    PotPlayer,
    Mpv,
    MediaPlayer,
    Edge,
    Chrome,
    Acrobat,
    Word,
    Excel,
    PowerPoint,
    LibreOffice,
    Notepad,
    Paint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledApp {
    pub kind: AppKind,
    pub label: &'static str,
    pub glyph: char,
    pub exe: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    Code,
    Video,
    Audio,
    Pdf,
    WordDoc,
    Spreadsheet,
    Presentation,
    Text,
    Image,
    Other,
}

impl EntryKind {
    pub fn from_path(path: &Path) -> Self {
        if path.is_dir() {
            return Self::Folder;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "rs" | "py" | "js" | "jsx" | "ts" | "tsx" | "json" | "toml" | "yaml" | "yml" | "md" | "html" | "css" | "sql" | "sh" | "bat" | "ps1" | "c" | "cpp" | "h" => Self::Code,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "wmv" | "flv" => Self::Video,
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" => Self::Audio,
            "pdf" => Self::Pdf,
            "docx" | "doc" | "odt" | "rtf" => Self::WordDoc,
            "xlsx" | "xls" | "csv" | "ods" => Self::Spreadsheet,
            "pptx" | "ppt" | "odp" => Self::Presentation,
            "txt" | "log" | "ini" | "cfg" => Self::Text,
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" => Self::Image,
            _ => Self::Other,
        }
    }

    pub fn preferred_apps(self) -> &'static [AppKind] {
        match self {
            Self::Folder => &[AppKind::Explorer, AppKind::VsCode, AppKind::Antigravity, AppKind::Claude, AppKind::Cursor, AppKind::Terminal],
            Self::Code => &[AppKind::VsCode, AppKind::Antigravity, AppKind::Cursor, AppKind::Claude, AppKind::Notepad],
            Self::Video => &[AppKind::Vlc, AppKind::MediaPlayer, AppKind::PotPlayer, AppKind::Mpv],
            Self::Audio => &[AppKind::MediaPlayer, AppKind::Vlc, AppKind::PotPlayer, AppKind::Mpv],
            Self::Pdf => &[AppKind::Edge, AppKind::Chrome, AppKind::Acrobat],
            Self::WordDoc => &[AppKind::Word, AppKind::LibreOffice, AppKind::Notepad],
            Self::Spreadsheet => &[AppKind::Excel, AppKind::LibreOffice, AppKind::VsCode, AppKind::Notepad],
            Self::Presentation => &[AppKind::PowerPoint, AppKind::LibreOffice],
            Self::Text => &[AppKind::Notepad, AppKind::VsCode, AppKind::Antigravity, AppKind::Cursor],
            Self::Image => &[AppKind::Paint, AppKind::Edge, AppKind::Chrome, AppKind::VsCode],
            Self::Other => &[AppKind::VsCode, AppKind::Notepad],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenWithChoice {
    Default { label: &'static str, glyph: char },
    App(InstalledApp),
    CustomExe { label: String, exe: PathBuf },
    PinCustomApp,
    MoreApps,
}

impl OpenWithChoice {
    pub fn label(&self) -> &str {
        match self {
            Self::Default { label, .. } => tr(label),
            Self::App(a) => a.label,
            Self::CustomExe { label, .. } => label,
            Self::PinCustomApp => tr("Pin Custom App"),
            Self::MoreApps => tr("More apps…"),
        }
    }

    pub fn glyph(&self) -> char {
        match self {
            Self::Default { glyph, .. } => *glyph,
            Self::App(a) => a.glyph,
            Self::CustomExe { .. } => '\u{E718}',
            Self::PinCustomApp => '\u{E710}',
            Self::MoreApps => '\u{E712}',
        }
    }

    pub fn subtitle(&self) -> &str {
        match self {
            Self::Default { .. } => tr("System default"),
            Self::CustomExe { .. } => tr("Pinned app"),
            Self::PinCustomApp => tr("Pin .exe for this type"),
            Self::App(a) => match a.kind {
                AppKind::Explorer => tr("File manager"),
                AppKind::VsCode | AppKind::Cursor => tr("Code editor"),
                AppKind::Antigravity => tr("AI IDE"),
                AppKind::Claude => tr("AI assistant"),
                AppKind::Terminal => tr("Command shell"),
                AppKind::Vlc | AppKind::PotPlayer | AppKind::Mpv | AppKind::MediaPlayer => tr("Media player"),
                AppKind::Edge | AppKind::Chrome => tr("Web browser"),
                AppKind::Acrobat => tr("PDF reader"),
                AppKind::Word | AppKind::LibreOffice => tr("Document"),
                AppKind::Excel => tr("Spreadsheet"),
                AppKind::PowerPoint => tr("Presentation"),
                AppKind::Notepad => tr("Text editor"),
                AppKind::Paint => tr("Image editor"),
            },
            Self::MoreApps => tr("Windows app picker"),
        }
    }
}

fn reg_app_path(exe_name: &str) -> Option<PathBuf> {
    let sub = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut buf = [0u16; 512];
        let mut len = size_of_val(&buf) as u32;
        let ok = unsafe { RegGetValueW(root, &HSTRING::from(&sub), None, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }.is_ok();
        if ok && let Some(n) = buf.iter().position(|c| *c == 0) {
            let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]).trim_matches('"'));
            if p.is_file() { return Some(p); }
        }
    }
    None
}

fn find_exe(candidates: &[PathBuf], reg_names: &[&str]) -> Option<PathBuf> {
    for c in candidates {
        if c.is_file() { return Some(c.clone()); }
    }
    for r in reg_names {
        if let Some(p) = reg_app_path(r) { return Some(p); }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for r in reg_names {
                let p = dir.join(r);
                if p.is_file() { return Some(p); }
            }
        }
    }
    None
}

fn discover_installed() -> Vec<InstalledApp> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let pf = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default());
    let pf86 = PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap_or_default());
    let win = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
    let specs: &[(AppKind, &str, char, Vec<PathBuf>, &[&str])] = &[
        (AppKind::Explorer, "Explorer", '\u{E8DA}', vec![win.join("explorer.exe")], &[]),
        (AppKind::VsCode, "VS Code", '\u{E943}', vec![local.join(r"Programs\Microsoft VS Code\Code.exe"), pf.join(r"Microsoft VS Code\Code.exe")], &["Code.exe"]),
        (AppKind::Antigravity, "Antigravity", '\u{E945}', vec![local.join(r"Programs\Antigravity\Antigravity.exe"), pf.join(r"Antigravity\Antigravity.exe")], &["Antigravity.exe"]),
        (AppKind::Claude, "Claude", '\u{E8BD}', vec![local.join(r"AnthropicClaude\claude.exe"), local.join(r"Programs\claude\Claude.exe")], &["Claude.exe", "claude.exe"]),
        (AppKind::Cursor, "Cursor", '\u{E943}', vec![local.join(r"Programs\cursor\Cursor.exe")], &["Cursor.exe"]),
        (AppKind::Terminal, "Terminal", '\u{E756}', vec![local.join(r"Microsoft\WindowsApps\wt.exe")], &["wt.exe"]),
        (AppKind::Vlc, "VLC", '\u{E714}', vec![pf.join(r"VideoLAN\VLC\vlc.exe"), pf86.join(r"VideoLAN\VLC\vlc.exe")], &["vlc.exe"]),
        (AppKind::PotPlayer, "PotPlayer", '\u{E714}', vec![pf.join(r"DAUM\PotPlayer\PotPlayerMini64.exe")], &["PotPlayerMini64.exe"]),
        (AppKind::Mpv, "mpv", '\u{E714}', vec![], &["mpv.exe"]),
        (AppKind::MediaPlayer, "Media Player", '\u{E8D6}', vec![pf86.join(r"Windows Media Player\wmplayer.exe")], &["wmplayer.exe"]),
        (AppKind::Edge, "Microsoft Edge", '\u{E774}', vec![pf86.join(r"Microsoft\Edge\Application\msedge.exe"), pf.join(r"Microsoft\Edge\Application\msedge.exe")], &["msedge.exe"]),
        (AppKind::Chrome, "Google Chrome", '\u{E774}', vec![pf.join(r"Google\Chrome\Application\chrome.exe"), pf86.join(r"Google\Chrome\Application\chrome.exe")], &["chrome.exe"]),
        (AppKind::Acrobat, "Adobe Acrobat", '\u{EA90}', vec![pf.join(r"Adobe\Acrobat DC\Acrobat\Acrobat.exe"), pf86.join(r"Adobe\Acrobat Reader DC\Reader\AcroRd32.exe")], &["Acrobat.exe", "AcroRd32.exe"]),
        (AppKind::Word, "Word", '\u{E8A5}', vec![pf.join(r"Microsoft Office\root\Office16\WINWORD.EXE"), pf86.join(r"Microsoft Office\root\Office16\WINWORD.EXE")], &["WINWORD.EXE"]),
        (AppKind::Excel, "Excel", '\u{E9F9}', vec![pf.join(r"Microsoft Office\root\Office16\EXCEL.EXE"), pf86.join(r"Microsoft Office\root\Office16\EXCEL.EXE")], &["EXCEL.EXE"]),
        (AppKind::PowerPoint, "PowerPoint", '\u{E8A1}', vec![pf.join(r"Microsoft Office\root\Office16\POWERPNT.EXE"), pf86.join(r"Microsoft Office\root\Office16\POWERPNT.EXE")], &["POWERPNT.EXE"]),
        (AppKind::LibreOffice, "LibreOffice", '\u{E8A5}', vec![pf.join(r"LibreOffice\program\soffice.exe"), pf86.join(r"LibreOffice\program\soffice.exe")], &["soffice.exe"]),
        (AppKind::Notepad, "Notepad", '\u{E70B}', vec![win.join(r"System32\notepad.exe")], &["notepad.exe"]),
        (AppKind::Paint, "Paint", '\u{E790}', vec![win.join(r"System32\mspaint.exe")], &["mspaint.exe"]),
    ];
    specs.iter().filter_map(|(k, l, g, cands, regs)| find_exe(cands, regs).map(|exe| InstalledApp { kind: *k, label: l, glyph: *g, exe })).collect()
}

pub fn installed_apps() -> &'static [InstalledApp] {
    static CACHE: OnceLock<Vec<InstalledApp>> = OnceLock::new();
    CACHE.get_or_init(discover_installed)
}

pub fn choices_for(path: &Path) -> Vec<OpenWithChoice> {
    let kind = EntryKind::from_path(path);
    let mut out = Vec::new();
    if kind != EntryKind::Folder {
        out.push(OpenWithChoice::Default { label: k!("Open"), glyph: '\u{E8E5}' });
    }
    for exe in load_pinned_apps(&pin_key_for(path)) {
        if exe.is_file() {
            let label = exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "App".into());
            out.push(OpenWithChoice::CustomExe { label, exe });
        }
    }
    let installed = installed_apps();
    for want in kind.preferred_apps() {
        if let Some(app) = installed.iter().find(|a| a.kind == *want) {
            out.push(OpenWithChoice::App(app.clone()));
        }
    }
    out.push(OpenWithChoice::PinCustomApp);
    out.push(OpenWithChoice::MoreApps);
    out
}

pub fn launch_choice(choice: &OpenWithChoice, target: &Path) {
    match choice {
        OpenWithChoice::Default { .. } => { let _ = super::items::launch_entry(target); }
        OpenWithChoice::CustomExe { exe, .. } => {
            let _ = Command::new(exe).arg(target).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        }
        OpenWithChoice::PinCustomApp => {}
        OpenWithChoice::App(app) => {
            let mut cmd = Command::new(&app.exe);
            if app.kind == AppKind::Terminal {
                cmd.args(["-d", &target.to_string_lossy()]);
            } else {
                cmd.arg(target);
            }
            let _ = cmd.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        }
        OpenWithChoice::MoreApps => {
            let _ = Command::new("rundll32.exe").args(["shell32.dll,OpenAs_RunDLL", &target.to_string_lossy()]).spawn();
        }
    }
}

pub struct OpenWithMenu {
    pub target: PathBuf,
    pub anchor: (f32, f32),
    pub choices: Vec<OpenWithChoice>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_kind_senses_folders_code_video_audio_pdf_and_docs() {
        assert_eq!(EntryKind::from_path(Path::new(r"C:\Windows")), EntryKind::Folder);
        assert_eq!(EntryKind::from_path(Path::new("main.py")), EntryKind::Code);
        assert_eq!(EntryKind::from_path(Path::new("clip.mp4")), EntryKind::Video);
        assert_eq!(EntryKind::from_path(Path::new("song.mp3")), EntryKind::Audio);
        assert_eq!(EntryKind::from_path(Path::new("spec.pdf")), EntryKind::Pdf);
        assert_eq!(EntryKind::from_path(Path::new("report.docx")), EntryKind::WordDoc);
    }
}
