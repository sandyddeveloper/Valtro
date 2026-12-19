//! The Tools tab: screenshots at the left, the file converter at the right.

mod render;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::capture::{self};
use super::convert::{self, Kind, Outcome, To};
use super::documents::{self, Engine};
use super::{News, choose, libre};
use crate::controls::system;
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::log;
use crate::panels::{Ctx, Panel, PanelId};
use crate::popups::PopupKind;
use crate::render::image::upload_pbgra;
use crate::search::shell::show_in_folder;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;
use render::{GAP, SHOT_W, made_text};

pub use render::{GLYPH_SHOT, GLYPH_TROUBLE, fitted};

pub(super) const GLYPH_DONE: char = '\u{E73E}';

#[derive(Clone, Debug, PartialEq)]
pub enum ToolAction {
    /// A screenshot of an area or window, or of the whole screen.
    Area,
    Screen,
    OpenShot(usize),
    /// The folder the screenshots are in.
    Folder,
    /// Pick files to convert.
    Choose,
    Convert(To),
    Cancel,
    /// Show what was made in its folder.
    Show,
    /// Put the files away.
    Clear,
    /// Where to get LibreOffice.
    GetLibre,
}

/// Where the converter is.
#[derive(Default)]
pub(super) enum Work {
    #[default]
    Empty,
    Ready { kind: Kind, files: Vec<String> },
    Running { job: u64, to: To, part: f32, kind: Kind, files: Vec<String>, stop: Arc<AtomicBool> },
    /// At least one file was made.
    Done(Outcome),
}

#[derive(Default)]
pub struct ToolsPanel {
    pub(super) shots: Vec<(PathBuf, ID2D1Bitmap1, (u32, u32))>,
    /// The screenshot key, as people write it.
    pub(super) key: String,
    pub(super) work: Work,
    /// What can convert the files there are, if they need one.
    pub(super) engine: Option<Engine>,
    /// Why the last try didn't work.
    pub(super) trouble: Option<String>,
    jobs: u64,
    pub(super) popups: Vec<PopupKind>,
}

impl ToolsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes new files in, unless it is busy.
    pub(super) fn take_files(&mut self, files: &[String]) {
        if matches!(self.work, Work::Running { .. }) {
            self.trouble = Some(tr("Wait for this one first").into());
            return;
        }
        match convert::together(files) {
            Some((kind, files)) => {
                self.engine = documents::engine(kind);
                self.work = Work::Ready { kind, files };
                self.trouble = None;
            }
            None => self.trouble = Some(tr("That kind of file can't be converted").into()),
        }
    }

    fn start(&mut self, to: To, ctx: &Ctx) {
        let (kind, files) = match std::mem::take(&mut self.work) {
            Work::Ready { kind, files } => (kind, files),
            other => {
                self.work = other;
                return;
            }
        };
        self.jobs += 1;
        self.trouble = None;
        let stop = convert::start(self.jobs, files.clone(), kind, to, ctx.tx.clone());
        self.work = Work::Running { job: self.jobs, to, part: 0.0, kind, files, stop };
    }

    pub(super) fn on_progress(&mut self, of: u64, now: f32) -> bool {
        match &mut self.work {
            Work::Running { job, part, .. } if *job == of => {
                *part = now;
                true
            }
            _ => false,
        }
    }

    pub(super) fn on_converted(&mut self, of: u64, o: &Outcome) -> bool {
        if !matches!(&self.work, Work::Running { job, .. } if *job == of) {
            return false;
        }
        let Work::Running { kind, files, .. } = std::mem::take(&mut self.work) else { return false };
        let note = |glyph, title: &str, detail| PopupKind::Note { glyph, title: title.into(), detail };
        self.trouble = None;
        if !o.made.is_empty() {
            let title = if o.failed.is_empty() { tr("Converted") } else { tr("Not all converted") };
            self.popups.push(note(GLYPH_DONE, title, made_text(&o.made)));
            self.work = Work::Done(o.clone());
            return true;
        }
        // Another format may still work. Stopped by hand: no words.
        self.work = Work::Ready { kind, files };
        if !o.stopped {
            self.popups.push(note(GLYPH_TROUBLE, tr("Not converted"), o.why.clone()));
            self.trouble = Some(o.why.clone());
        }
        true
    }
}

impl Panel for ToolsPanel {
    fn id(&self) -> PanelId {
        PanelId::Tools
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        let key = ctx.cfg.screenshots.key;
        self.key = if key == Default::default() { String::new() } else { key.to_string() };
        capture::look(ctx.tx.clone());
        // An Office may have come since.
        if let Work::Ready { kind, .. } = &self.work {
            self.engine = documents::engine(*kind);
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.trouble = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.draw_shots(p, RectF { w: SHOT_W, ..area }, hits);
        self.draw_convert(p, RectF { x: area.x + SHOT_W + GAP, w: area.w - SHOT_W - GAP, ..area }, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Tool(a) = a else { return false };
        match a {
            ToolAction::Area => ctx.tx.send(AppEvent::Screenshot { whole: false }),
            ToolAction::Screen => ctx.tx.send(AppEvent::Screenshot { whole: true }),
            ToolAction::OpenShot(i) => {
                if let Some((file, ..)) = self.shots.get(*i) {
                    system::open(&file.to_string_lossy());
                }
            }
            ToolAction::Folder => {
                let dir = capture::folder();
                // Before the first screenshot there is none yet.
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    log::debug(&format!("screenshots folder: {e}"));
                }
                system::open(&dir.to_string_lossy());
            }
            ToolAction::Choose => choose::choose(ctx.tx.clone()),
            ToolAction::Convert(to) => self.start(*to, ctx),
            ToolAction::Cancel => {
                if let Work::Running { stop, .. } = &self.work {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            ToolAction::Show => {
                if let Work::Done(o) = &self.work {
                    if let Some(f) = o.made.first() {
                        show_in_folder(f);
                    }
                }
            }
            ToolAction::GetLibre => system::open(libre::SITE),
            ToolAction::Clear => {
                self.work = Work::Empty;
                self.trouble = None;
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        let AppEvent::Tool(news) = e else { return false };
        match news {
            News::DragIn => false,
            News::Files(files) => {
                self.take_files(files);
                true
            }
            News::Shot(s) => {
                if s.is_ok() {
                    capture::look(ctx.tx.clone());
                }
                false
            }
            News::Shots(list) => {
                let load = |t: &capture::Thumb| {
                    upload_pbgra(ctx.dev, t.size.0, t.size.1, &t.px).ok().map(|b| (t.file.clone(), b, t.size))
                };
                self.shots = list.iter().filter_map(load).collect();
                true
            }
            News::Progress { job, part } => self.on_progress(*job, *part),
            News::Converted { job, outcome } => self.on_converted(*job, outcome),
        }
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }
}
