//! File naming, atomic temp-part staging, folder creation, and picture transcoding.

use std::fs::OpenOptions;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
use windows::core::HSTRING;

use super::super::office::Made;
use super::super::pdf::{self, Page};
use super::{To, cannot};
use crate::render::picture;

pub(super) const UNREADABLE: &str = k!("Windows can't read that picture");
pub(super) const NO_ROOM: &str = k!("That folder can't be written to");

/// A name in `dir` nothing has yet: "a.png", "a (2).png", …
pub fn free_name(dir: &Path, stem: &str, ending: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(format!("{stem}.{ending}"));
    if !taken(&first) {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}).{ending}"))).find(|p| !taken(p)).unwrap_or(first)
}

/// Goes on with the next free name while others take them in between.
pub(super) fn until_free<T>(
    dir: &Path,
    stem: &str,
    ending: &str,
    make: impl Fn(&Path) -> io::Result<T>,
) -> io::Result<(PathBuf, T)> {
    const TRIES: usize = 50;
    let mut last = io::Error::from(ErrorKind::AlreadyExists);
    for _ in 0..TRIES {
        let path = free_name(dir, stem, ending, Path::exists);
        match make(&path) {
            Ok(t) => return Ok((path, t)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Writes `bytes` to a file that wasn't there before.
pub fn write_new(dir: &Path, stem: &str, ending: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let (path, mut file) = until_free(dir, stem, ending, |p| OpenOptions::new().write(true).create_new(true).open(p))?;
    file.write_all(bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&path);
    })?;
    Ok(path)
}

/// A file being made, under a name that says so; it goes away unless it is
/// finished.
pub(super) struct Unfinished(pub(super) PathBuf);

impl Unfinished {
    pub(super) fn begin(dir: &Path, name: &str) -> io::Result<Unfinished> {
        write_new(dir, name, "part", &[]).map(Unfinished)
    }

    /// Gives it its name; a file that has it already stays as it is.
    pub(super) fn finish(self, dir: &Path, stem: &str, ending: &str) -> io::Result<PathBuf> {
        let from = HSTRING::from(self.0.as_path());
        let moved = |to: &Path| {
            unsafe { MoveFileExW(&from, &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from)
        };
        until_free(dir, stem, ending, moved).map(|(path, _)| path)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // Finished, it is no longer under this name.
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The picture upright, at full size.
fn read(wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory, file: &str) -> Result<(u32, u32, Vec<u8>), String> {
    picture::open(wic, Path::new(file))
        .and_then(|p| picture::pixels(wic, &p, u32::MAX))
        .map_err(|e| cannot(UNREADABLE, e))
}

/// A picture file's new bytes.
pub(super) fn picture_bytes(
    files: &[String],
    to: To,
    stop: &AtomicBool,
    progress: &dyn Fn(f32),
) -> Result<Vec<u8>, String> {
    let wic = picture::factory().map_err(|e| cannot(k!("Windows' picture support is missing"), e))?;
    let format = match to {
        To::Jpg | To::Pdf => picture::Format::Jpeg,
        To::Bmp => picture::Format::Bmp,
        To::Tiff => picture::Format::Tiff,
        _ => picture::Format::Png,
    };
    let encode = |file: &String| -> Result<Page, String> {
        let (w, h, px) = read(&wic, file)?;
        let jpeg = picture::encode(&wic, w, h, &px, format)
            .map_err(|e| cannot(k!("That picture couldn't be written"), e))?;
        Ok(Page { jpeg, size: (w, h) })
    };
    if to != To::Pdf {
        return files.first().ok_or_else(|| crate::i18n::tr(UNREADABLE).to_string()).and_then(encode).map(|p| p.jpeg);
    }
    let mut pages = Vec::new();
    for (i, f) in files.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        // Which one it is matters among many.
        let named = |why: String| format!("{why}: {}", Path::new(f).file_name().unwrap_or_default().to_string_lossy());
        pages.push(encode(f).map_err(|e| if files.len() > 1 { named(e) } else { e })?);
        progress((i + 1) as f32 / files.len() as f32);
    }
    Ok(pdf::write(&pages))
}

/// A name Windows takes: sheets may be called things files may not.
pub(super) fn cleaned(name: &str) -> String {
    let ok = |c: char| !c.is_control() && !"<>:\"/\\|?*".contains(c);
    let name: String = name.chars().map(|c| if ok(c) { c } else { '_' }).collect();
    name.trim().trim_end_matches('.').to_string()
}

/// A folder called `name` that wasn't there before.
fn new_folder(dir: &Path, name: &str) -> io::Result<PathBuf> {
    free_folder(dir, name, |p| std::fs::create_dir(p))
}

/// Does `make` with the first free name for a folder: "a", "a (2)", …
fn free_folder(dir: &Path, name: &str, make: impl Fn(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} ({n})")));
    for path in names.map(|n| dir.join(n)).take(1000) {
        match make(&path) {
            // (Moving onto a folder is "access denied".)
            Err(_) if path.exists() => {}
            done => return done.map(|()| path),
        }
    }
    Err(io::Error::from(ErrorKind::AlreadyExists))
}

/// Puts what was made next to the original: one file, or a folder of them
/// ("report 01.png", "prices - May.csv").
pub(super) fn place(made: &[Made], dir: &Path, stem: &str, ending: &str, stop: &AtomicBool) -> io::Result<PathBuf> {
    if let [(one, _)] = made {
        let part = Unfinished::begin(dir, &format!("{stem}.{ending}"))?;
        std::fs::copy(one, &part.0)?;
        return part.finish(dir, stem, ending);
    }
    // Under a name that says it isn't finished, until it is.
    let folder = new_folder(dir, &format!("{stem}.part"))?;
    let digits = made.len().to_string().len();
    let fill = || {
        for (i, (file, name)) in made.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(io::Error::from(ErrorKind::Interrupted));
            }
            let own = if name.is_empty() {
                format!("{stem} {:0digits$}", i + 1)
            } else {
                format!("{stem} - {}", cleaned(name))
            };
            std::fs::copy(file, free_name(&folder, &own, ending, Path::exists))?;
        }
        let from = HSTRING::from(folder.as_path());
        free_folder(dir, stem, |to| {
            unsafe { MoveFileExW(&from, &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from)
        })
    };
    fill().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&folder);
    })
}
