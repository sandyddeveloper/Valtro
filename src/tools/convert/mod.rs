//! Files into other formats, next to the originals, which stay as they are.

mod files;
#[cfg(test)]
mod tests;

use std::io::ErrorKind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::documents::{self, Engine, WorkDir};
use super::{News, media};
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net;
use crate::render::picture;
use files::{NO_ROOM, Unfinished, picture_bytes, place};

#[cfg(test)]
pub use files::free_name;
pub use files::write_new;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Picture,
    Sound,
    Video,
    Document,
    Pdf,
    Sheet,
    Slides,
}

impl Kind {
    /// Converted by Office, or from a PDF.
    pub fn is_document(self) -> bool {
        !matches!(self, Kind::Picture | Kind::Sound | Kind::Video)
    }
}

pub const SOUND: [&str; 9] = ["mp3", "m4a", "wav", "flac", "wma", "aac", "ogg", "opus", "amr"];
pub const VIDEO: [&str; 10] = ["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mts", "mpg"];

pub const DOCUMENT: [&str; 7] = ["docx", "doc", "docm", "dotx", "rtf", "odt", "txt"];
pub const SHEET: [&str; 6] = ["xlsx", "xls", "xlsm", "xlsb", "ods", "csv"];
pub const SLIDES: [&str; 6] = ["pptx", "ppt", "pptm", "ppsx", "pps", "odp"];

/// Every ending that can be converted.
pub fn endings() -> impl Iterator<Item = &'static str> {
    let of = |l: &'static [&'static str]| l.iter().copied();
    of(&picture::ENDINGS)
        .chain(of(&SOUND))
        .chain(of(&VIDEO))
        .chain(of(&DOCUMENT))
        .chain(of(&SHEET))
        .chain(of(&SLIDES))
        .chain(["pdf"])
}

/// What a file can be made into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Png,
    Jpg,
    Pdf,
    Bmp,
    Tiff,
    Mp4,
    /// A smaller film: 720 lines.
    Mp4Small,
    Mp3,
    M4a,
    Wav,
    Flac,
    Docx,
    Rtf,
    Txt,
    Xlsx,
    /// A file for each sheet.
    Csv,
    Pptx,
}

impl To {
    pub fn label(self) -> &'static str {
        match self {
            To::Png => "PNG",
            To::Jpg => "JPG",
            To::Pdf => "PDF",
            To::Bmp => "BMP",
            To::Tiff => "TIFF",
            To::Mp4 => "MP4",
            To::Mp4Small => "MP4 720p",
            To::Mp3 => "MP3",
            To::M4a => "M4A",
            To::Wav => "WAV",
            To::Flac => "FLAC",
            To::Docx => "Word",
            To::Rtf => "RTF",
            To::Txt => crate::i18n::tr("Text"),
            To::Xlsx => "Excel",
            To::Csv => "CSV",
            To::Pptx => "PowerPoint",
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            To::Png => "png",
            To::Jpg => "jpg",
            To::Pdf => "pdf",
            To::Bmp => "bmp",
            To::Tiff => "tiff",
            To::Mp4 | To::Mp4Small => "mp4",
            To::Mp3 => "mp3",
            To::M4a => "m4a",
            To::Wav => "wav",
            To::Flac => "flac",
            To::Docx => "docx",
            To::Rtf => "rtf",
            To::Txt => "txt",
            To::Xlsx => "xlsx",
            To::Csv => "csv",
            To::Pptx => "pptx",
        }
    }
}

pub fn ending_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn kind_of(path: &str) -> Option<Kind> {
    let e = ending_of(path);
    let e = e.as_str();
    let kinds: [(&[&str], Kind); 7] = [
        (&picture::ENDINGS, Kind::Picture),
        (&SOUND, Kind::Sound),
        (&VIDEO, Kind::Video),
        (&DOCUMENT, Kind::Document),
        (&["pdf"], Kind::Pdf),
        (&SHEET, Kind::Sheet),
        (&SLIDES, Kind::Slides),
    ];
    kinds.into_iter().find(|(all, _)| all.contains(&e)).map(|(_, k)| k)
}

/// The files of the first one's kind: what is converted together.
pub fn together(files: &[String]) -> Option<(Kind, Vec<String>)> {
    let kind = files.iter().find_map(|f| kind_of(f))?;
    Some((kind, files.iter().filter(|f| kind_of(f) == Some(kind)).cloned().collect()))
}

/// What to offer for `files`, with what is on this PC: not the format they
/// already have.
pub fn offers(kind: Kind, files: &[String], engine: Option<Engine>) -> Vec<To> {
    let all: &[To] = match kind {
        Kind::Picture => &[To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp],
        Kind::Sound => &[To::Mp3, To::M4a, To::Wav, To::Flac],
        Kind::Video => &[To::Mp4, To::Mp4Small, To::Mp3, To::Wav],
        // LibreOffice takes a PDF's text for drawings.
        Kind::Pdf if engine == Some(Engine::Libre) => &[To::Docx, To::Jpg, To::Png],
        Kind::Pdf if engine.is_some() => &[To::Docx, To::Txt, To::Jpg, To::Png],
        Kind::Pdf => &[To::Jpg, To::Png],
        _ if engine.is_none() => &[],
        Kind::Document => &[To::Pdf, To::Docx, To::Txt, To::Rtf, To::Jpg, To::Png],
        Kind::Sheet => &[To::Pdf, To::Xlsx, To::Csv],
        Kind::Slides => &[To::Pdf, To::Pptx, To::Jpg, To::Png],
    };
    let same = |to: To, file: &str| match ending_of(file).as_str() {
        "jpeg" | "jfif" => to == To::Jpg,
        "tif" => to == To::Tiff,
        e => to != To::Mp4Small && e == to.ending(),
    };
    all.iter().copied().filter(|to| !files.iter().all(|f| same(*to, f))).collect()
}

/// Says `what`, and notes why.
/// Logs why, in English; gives `what` (a key) in the current language.
pub fn cannot(what: &str, e: impl std::fmt::Display) -> String {
    log::debug(&format!("convert: {what}: {e}"));
    crate::i18n::tr(what).to_string()
}

/// One new file from `files` (several pictures become one PDF).
fn make(files: &[String], kind: Kind, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<String, String> {
    let first = Path::new(&files[0]);
    let (dir, stem) = first.parent().zip(first.file_stem()).ok_or(crate::i18n::tr("That file has no name"))?;
    let stem = stem.to_string_lossy();
    if kind.is_document() {
        let work = WorkDir::new().map_err(|e| cannot(k!("There is no room to work in"), e))?;
        let made = documents::make(first, kind, to, &work, stop, progress)?;
        if stop.load(Ordering::Relaxed) || made.is_empty() {
            return Err(if made.is_empty() { crate::i18n::tr("Nothing came out of that file").into() } else { String::new() });
        }
        let placed = place(&made, dir, &stem, to.ending(), stop).map(|p| p.to_string_lossy().into_owned());
        return placed.map_err(|e| if e.kind() == ErrorKind::Interrupted { String::new() } else { cannot(NO_ROOM, e) });
    }
    let part = Unfinished::begin(dir, &format!("{stem}.{}", to.ending())).map_err(|e| cannot(NO_ROOM, e))?;
    match kind {
        Kind::Picture => std::fs::write(&part.0, picture_bytes(files, to, stop, progress)?).map_err(|e| cannot(NO_ROOM, e))?,
        _ => media::convert(first, &part.0, to, stop, progress)?,
    }
    let done = part.finish(dir, &stem, to.ending()).map_err(|e| cannot(NO_ROOM, e))?;
    Ok(done.to_string_lossy().into_owned())
}

/// How a job went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub made: Vec<String>,
    /// The files that couldn't be converted, and why the first one couldn't.
    pub failed: Vec<String>,
    pub why: String,
    pub stopped: bool,
}

/// Converts `files` one after another (pictures into one PDF together). One
/// that can't be converted doesn't keep the others from it.
pub fn convert(files: &[String], kind: Kind, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Outcome {
    let jobs: Vec<&[String]> = if to == To::Pdf && kind == Kind::Picture { vec![files] } else { files.chunks(1).collect() };
    let mut out = Outcome::default();
    for (i, job) in jobs.iter().enumerate() {
        let part = |p: f32| progress((i as f32 + p) / jobs.len() as f32);
        let done = if stop.load(Ordering::Relaxed) { Err(String::new()) } else { make(job, kind, to, stop, &part) };
        match done {
            Ok(file) => out.made.push(file),
            // Stopped.
            Err(why) if why.is_empty() => {
                out.stopped = true;
                break;
            }
            Err(why) => {
                if out.failed.is_empty() {
                    out.why = why;
                }
                out.failed.push(job[0].clone());
            }
        }
        part(1.0);
    }
    out
}

/// The job going on, to stop it when the app ends.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

fn running() -> std::sync::MutexGuard<'static, Option<Arc<AtomicBool>>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Stops what is running and waits (not for long) until its unfinished file
/// is gone.
pub fn end() {
    const WAIT: Duration = Duration::from_secs(3);
    let since = Instant::now();
    if let Some(stop) = running().as_ref() {
        stop.store(true, Ordering::Relaxed);
    }
    while running().is_some() && since.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs a job in the background, telling `tx` how it goes. The flag stops it.
pub fn start(job: u64, files: Vec<String>, kind: Kind, to: To, tx: EventSender) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    *running() = Some(stop.clone());
    net::spawn("convert", move || {
        let tell = std::sync::Mutex::new((tx.clone(), 0.0f32));
        let progress = |part: f32| {
            // A hundred steps are plenty.
            if let Ok(mut t) = tell.lock() {
                if part - t.1 >= 0.01 {
                    t.1 = part;
                    t.0.send(AppEvent::Tool(News::Progress { job, part }));
                }
            }
        };
        let outcome = convert(&files, kind, to, &flag, &progress);
        *running() = None;
        tx.send(AppEvent::Tool(News::Converted { job, outcome }));
    });
    stop
}
