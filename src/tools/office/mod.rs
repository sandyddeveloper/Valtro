//! Documents, spreadsheets and presentations into other formats, by the
//! Microsoft Office on this PC. It works unseen, on a copy, and runs no
//! macros; an Office the user is working in is left as it is.

mod com;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::Win32::Foundation::RPC_E_CALL_REJECTED;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CLSIDFromProgID, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{Error, GUID, HSTRING, Result};

use super::convert::{Kind, To};
use crate::log;
use com::{Obj, none, ours, processes, text, wait_gone};

pub use com::end;

/// Never a real one: a locked file is then refused instead of asked about.
const NO_PASSWORD: &str = "\u{1}none";
const MACROS_OFF: i32 = 3;
const UTF8: i32 = 65001;

/// The Office program for a kind of file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Program {
    Word,
    Excel,
    PowerPoint,
}

impl Program {
    pub(super) fn of(kind: Kind) -> Option<Program> {
        match kind {
            Kind::Document | Kind::Pdf => Some(Program::Word),
            Kind::Sheet => Some(Program::Excel),
            Kind::Slides => Some(Program::PowerPoint),
            Kind::Picture | Kind::Sound | Kind::Video => None,
        }
    }

    fn class(self) -> Result<GUID> {
        let name = match self {
            Program::Word => "Word.Application",
            Program::Excel => "Excel.Application",
            Program::PowerPoint => "PowerPoint.Application",
        };
        unsafe { CLSIDFromProgID(&HSTRING::from(name)) }
    }

    fn exe(self) -> &'static str {
        match self {
            Program::Word => "WINWORD.EXE",
            Program::Excel => "EXCEL.EXE",
            Program::PowerPoint => "POWERPNT.EXE",
        }
    }

    /// The collection of its open files.
    fn files(self) -> &'static str {
        match self {
            Program::Word => "Documents",
            Program::Excel => "Workbooks",
            Program::PowerPoint => "Presentations",
        }
    }

    /// `DisplayAlerts` that asks nothing.
    fn quiet(self) -> VARIANT {
        match self {
            Program::Word => 0.into(),
            Program::Excel => false.into(),
            Program::PowerPoint => 1.into(),
        }
    }
}

/// Office can convert this kind here.
pub fn can(kind: Kind) -> bool {
    Program::of(kind).is_some_and(|p| p.class().is_ok())
}

/// An Office program at work.
struct Office<'a> {
    program: Program,
    app: Obj<'a>,
    /// Nobody else uses it: it was started for this and can go after it.
    own: bool,
}

impl<'a> Office<'a> {
    fn open(program: Program, pid: &AtomicU32, halt: &'a AtomicBool) -> Result<Office<'a>> {
        let class = program.class()?;
        let exe = program.exe();
        let before: Vec<u32> = processes().iter().filter(|p| p.2.eq_ignore_ascii_case(exe)).map(|p| p.0).collect();
        let app = Obj(unsafe { CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER) }?, halt);
        pid.store(ours(exe, &before, &processes()).unwrap_or(0), Ordering::Relaxed);
        let files = app.object(program.files(), &[])?.number("Count")?;
        // PowerPoint says -1 for yes, the others true (-1 too, as a number).
        let seen = app.number("Visible")? != 0;
        let office = Office { program, app, own: !seen && files == 0 };
        if office.own {
            office.app.set("DisplayAlerts", program.quiet())?;
        } else if program != Program::PowerPoint {
            // There is only ever one PowerPoint, and it opens files without a
            // window; in the user's Word or Excel the copy would pop up.
            return Err(Error::new(RPC_E_CALL_REJECTED, "in use"));
        }
        Ok(office)
    }

    /// Opens it with macros off. What the program did about them before is
    /// put back at once.
    fn open_file(&self, file: &Path) -> Result<Obj<'a>> {
        const MACROS: &str = "AutomationSecurity";
        let was = self.app.call(MACROS, &[])?;
        self.app.set(MACROS, MACROS_OFF.into())?;
        let opened = self.open_safe(file);
        if let Err(e) = self.app.set(MACROS, was) {
            log::debug(&format!("office: {e}"));
        }
        opened
    }

    fn open_safe(&self, file: &Path) -> Result<Obj<'a>> {
        let files = self.app.object(self.program.files(), &[])?;
        match self.program {
            // No questions about converting, read only, not in "recent".
            Program::Word => files.object("Open", &[text(file), false.into(), true.into(), false.into(), NO_PASSWORD.into()]),
            // Without updating links, read only.
            Program::Excel => files.object("Open", &[text(file), 0.into(), true.into(), none(), NO_PASSWORD.into()]),
            // Read only, without a window.
            Program::PowerPoint => {
                let with_password = format!("{}::{NO_PASSWORD}::", file.to_string_lossy());
                files.object("Open", &[with_password.as_str().into(), (-1).into(), 0.into(), 0.into()])
            }
        }
    }

    fn close_file(&self, file: &Obj) -> Result<VARIANT> {
        match self.program {
            Program::PowerPoint => file.call("Close", &[]),
            // Without saving.
            _ => file.call("Close", &[0.into()]),
        }
    }
}

impl Drop for Office<'_> {
    fn drop(&mut self) {
        if !self.own {
            return;
        }
        let left = self.app.object(self.program.files(), &[]).and_then(|f| f.number("Count"));
        let ended = match left {
            Ok(0) => self.app.call("Quit", &[]).map(|_| ()),
            // The user opened something and Office put it in here: theirs now.
            Ok(_) => {
                // (The number for "ask everything" in Word; true in Excel.)
                let ask = if self.program == Program::PowerPoint { 2 } else { -1 };
                self.app.set("DisplayAlerts", ask.into()).and_then(|()| self.app.set("Visible", (-1).into()))
            }
            // Ended by `end`.
            Err(e) => Err(e),
        };
        if let Err(e) = ended {
            log::debug(&format!("office: {e}"));
        }
    }
}

/// A file made in `out`, and what to add to its name if there are several.
pub type Made = (PathBuf, String);

fn word(doc: &Obj, to: To, out: &Path) -> Result<Vec<Made>> {
    let file = out.join(format!("made.{}", to.ending()));
    match to {
        To::Docx | To::Rtf | To::Txt => {
            let format = match to {
                To::Docx => 16,
                To::Rtf => 6,
                _ => 7,
            };
            // The fifth: not among the recent files.
            let mut args = vec![text(&file), format.into(), none(), none(), false.into()];
            if to == To::Txt {
                args.extend((0..6).map(|_| none()));
                args.push(UTF8.into());
            }
            doc.call("SaveAs2", &args)?
        }
        _ => doc.call("ExportAsFixedFormat", &[text(&file), 17.into()])?,
    };
    Ok(vec![(file, String::new())])
}

/// CSV holds one sheet: each gets a file.
fn excel(book: &Obj, to: To, out: &Path) -> Result<Vec<Made>> {
    let file = out.join(format!("made.{}", to.ending()));
    match to {
        To::Xlsx => book.call("SaveAs", &[text(&file), 51.into()])?,
        To::Csv => {
            let sheets = book.object("Worksheets", &[])?;
            return (1..=sheets.number("Count")?)
                .map(|i| {
                    let sheet = sheets.object("Item", &[i.into()])?;
                    let name = sheet.words("Name")?;
                    let file = out.join(format!("{i}.csv"));
                    sheet.call("SaveAs", &[text(&file), 62.into()])?;
                    Ok((file, name))
                })
                .collect();
        }
        _ => book.call("ExportAsFixedFormat", &[0.into(), text(&file)])?,
    };
    Ok(vec![(file, String::new())])
}

fn powerpoint(show: &Obj, to: To, out: &Path) -> Result<Vec<Made>> {
    let file = out.join(format!("made.{}", to.ending()));
    let format = if to == To::Pptx { 24 } else { 32 };
    show.call("SaveAs", &[text(&file), format.into()])?;
    Ok(vec![(file, String::new())])
}

/// Makes `to` out of `file`, into the folder `out`. `pid` tells which
/// program is at work, for `end`.
pub fn make(kind: Kind, file: &Path, to: To, out: &Path, pid: &AtomicU32, stop: &AtomicBool) -> Result<Vec<Made>> {
    let program = Program::of(kind).ok_or_else(Error::empty)?;
    let office = Office::open(program, pid, stop)?;
    let made = if stop.load(Ordering::Relaxed) { Ok(Vec::new()) } else { work(&office, file, to, out) };
    let own = office.own;
    // PowerPoint only goes once nothing holds on to it.
    drop(office);
    if own {
        wait_gone(pid.load(Ordering::Relaxed));
    }
    made
}

fn work(office: &Office, file: &Path, to: To, out: &Path) -> Result<Vec<Made>> {
    let opened = office.open_file(file)?;
    let made = match office.program {
        Program::Word => word(&opened, to, out),
        Program::Excel => excel(&opened, to, out),
        Program::PowerPoint => powerpoint(&opened, to, out),
    };
    if let Err(e) = office.close_file(&opened) {
        log::debug(&format!("office: {e}"));
    }
    made
}
