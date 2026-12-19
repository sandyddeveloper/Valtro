//! The Tools panel rendering helpers: screenshots tile, converter tile, and layout.

use std::path::{Path, PathBuf};

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::super::capture::SHOWN;
use super::super::convert::{self, Kind, Outcome};
use super::{ToolAction, ToolsPanel, Work};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) const GAP: f32 = 8.0;
const PAD: f32 = 14.0;
const RADIUS: f32 = 16.0;
pub(super) const SHOT_W: f32 = 244.0;
const HEAD: f32 = 20.0;
const BUTTON_H: f32 = 32.0;
const CHIP_H: f32 = 28.0;
const CHIP_PAD: f32 = 13.0;
const TILE_ALPHA: u8 = 0x12;
const BUTTON_ALPHA: u8 = 0x1C;

const GLYPH_AREA: char = '\u{EF20}';
const GLYPH_SCREEN: char = '\u{E7F4}';
const GLYPH_FOLDER: char = '\u{E838}';
const GLYPH_FILES: char = '\u{E896}';
const GLYPH_CLOSE: char = '\u{E711}';
pub const GLYPH_SHOT: char = '\u{E722}';
pub const GLYPH_TROUBLE: char = '\u{E783}';

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// "holiday.png", or "4 pictures".
pub(super) fn called(kind: Kind, files: &[String]) -> String {
    match (files, kind) {
        ([one], _) => file_name(one),
        (many, Kind::Picture) => trf("{} pictures", &[&many.len()]),
        (many, Kind::Sound) => trf("{} sound files", &[&many.len()]),
        (many, Kind::Video) => trf("{} videos", &[&many.len()]),
        (many, Kind::Document) => trf("{} documents", &[&many.len()]),
        (many, Kind::Pdf) => trf("{} PDFs", &[&many.len()]),
        (many, Kind::Sheet) => trf("{} spreadsheets", &[&many.len()]),
        (many, Kind::Slides) => trf("{} presentations", &[&many.len()]),
    }
}

/// "Saved as holiday.jpg", or "4 files saved".
pub(super) fn made_text(made: &[String]) -> String {
    match made {
        [one] => trf("Saved as {}", &[&file_name(one)]),
        many => trf("{} files saved", &[&many.len()]),
    }
}

/// What to say below it: which weren't converted, if any.
pub(super) fn rest_text(o: &Outcome) -> String {
    match o.failed.as_slice() {
        [] if o.stopped => tr("Stopped; the rest wasn't converted").into(),
        [] => tr("Next to the original, which is unchanged").into(),
        [one] => trf("Not converted: {}", &[&file_name(one)]),
        many => trf("Not converted: {} and {} more", &[&file_name(&many[0]), &(many.len() - 1)]),
    }
}

/// A picture in the middle of `r`, whole.
pub fn fitted(px: (u32, u32), r: RectF) -> RectF {
    let (w, h) = (px.0.max(1) as f32, px.1.max(1) as f32);
    let k = (r.w / w).min(r.h / h);
    RectF { x: r.x + (r.w - w * k) / 2.0, y: r.y + (r.h - h * k) / 2.0, w: w * k, h: h * k }
}

/// A button's width for `label`: at least `least`, wider for longer words.
fn fit(p: &Painter, label: &str, least: f32) -> f32 {
    let st = TextStyle { size: 12.5, weight: 600, ..TextStyle::default() };
    (p.text_width(label, &st).ceil() + 2.0 * CHIP_PAD + 8.0).max(least)
}

fn head(p: &mut Painter, r: RectF, title: &str) {
    let theme = p.theme.clone();
    p.round_rect(r, RADIUS, faint(theme.text, TILE_ALPHA));
    let st = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
    let inner = r.inset(PAD);
    p.text(title, RectF { w: inner.w - 26.0, h: HEAD, ..inner }, &st);
}

/// A small button in a tile's top right corner.
fn corner(p: &mut Painter, r: RectF, glyph: char, size: f32, a: ToolAction, hits: &mut Vec<HitRegion>) {
    let b = RectF { x: r.x + r.w - PAD - 22.0, y: r.y + PAD - 3.0, w: 26.0, h: 26.0 };
    let color = p.theme.subtext;
    p.icon(glyph, b, size, color);
    hits.push(HitRegion { rect: b, action: Action::Tool(a), drag: false });
}

fn button(p: &mut Painter, r: RectF, glyph: Option<char>, label: &str, a: ToolAction, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.round_rect(r, r.h / 2.0, faint(theme.text, BUTTON_ALPHA));
    let st = TextStyle { size: 12.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
    match glyph {
        Some(g) => {
            let w = p.text_width(label, &st).ceil() + 1.0;
            let x = r.x + (r.w - w - 22.0) / 2.0;
            p.icon(g, RectF { x, w: 16.0, ..r }, 14.0, theme.text);
            p.text(label, RectF { x: x + 22.0, w, ..r }, &st);
        }
        None => p.text(label, r, &st),
    }
    hits.push(HitRegion { rect: r, action: Action::Tool(a), drag: false });
}

impl ToolsPanel {
    pub(super) fn draw_shots(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        head(p, r, tr("Screenshot"));
        let inner = r.inset(PAD);
        let st = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        p.text(&self.key, RectF { h: HEAD, w: inner.w - 28.0, ..inner }, &st);
        corner(p, r, GLYPH_FOLDER, 13.0, ToolAction::Folder, hits);
        let y = inner.y + HEAD + 8.0;
        let w = (inner.w - GAP) / 2.0;
        button(p, RectF { x: inner.x, y, w, h: BUTTON_H }, Some(GLYPH_AREA), tr("Area"), ToolAction::Area, hits);
        button(p, RectF { x: inner.x + w + GAP, y, w, h: BUTTON_H }, Some(GLYPH_SCREEN), tr("Screen"), ToolAction::Screen, hits);
        let row = RectF { y: y + BUTTON_H + 10.0, h: inner.y + inner.h - y - BUTTON_H - 10.0, ..inner };
        if self.shots.is_empty() {
            let st = TextStyle { size: 12.0, align: Align::Center, ..st };
            p.text(tr("The last ones show here"), row, &st);
            return;
        }
        let tw = (row.w - GAP * (SHOWN as f32 - 1.0)) / SHOWN as f32;
        for (i, (_, bmp, size)) in self.shots.iter().enumerate() {
            draw_shot_thumb(p, row, tw, i, bmp, *size, &theme, hits);
        }
    }

    pub(super) fn draw_convert(&self, p: &mut Painter, r: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        head(p, r, tr("Convert files"));
        let all = r.inset(PAD);
        let inner = RectF { y: all.y + HEAD + 8.0, h: all.h - HEAD - 8.0, ..all };
        let name = TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() };
        let soft = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        let line = |n: f32| RectF { y: inner.y + n, h: 18.0, ..inner };
        let foot = RectF { y: inner.y + inner.h - BUTTON_H, h: BUTTON_H, ..inner };
        let trouble = self.trouble.as_deref();
        match &self.work {
            Work::Empty => {
                p.icon(GLYPH_FILES, RectF { h: 30.0, ..inner }, 20.0, theme.subtext);
                let mid = TextStyle { align: Align::Center, ..soft };
                p.text(trouble.unwrap_or(tr("Drop pictures, videos or documents here")), line(34.0), &mid);
                let label = tr("Choose files");
                let w = fit(p, label, 124.0).min(foot.w);
                button(p, RectF { x: foot.x + (foot.w - w) / 2.0, w, ..foot }, None, label, ToolAction::Choose, hits);
            }
            Work::Ready { kind, files } => {
                corner(p, r, GLYPH_CLOSE, 11.0, ToolAction::Clear, hits);
                p.text(&called(*kind, files), line(0.0), &name);
                let missing = kind.is_document() && self.engine.is_none();
                let hint = match kind {
                    Kind::Pdf if missing => tr("Into Word it needs Office or LibreOffice"),
                    _ if missing => tr("Needs Office or LibreOffice (free)"),
                    Kind::Picture if files.len() > 1 => tr("Make them… (one PDF for all)"),
                    _ => tr("Make it…"),
                };
                p.text(trouble.unwrap_or(hint), line(20.0), &soft);
                let (mut x, mut y) = (inner.x, inner.y + 46.0);
                let offers = convert::offers(*kind, files, self.engine).into_iter().map(|to| (to.label(), ToolAction::Convert(to)));
                for (label, action) in offers.chain(missing.then_some((tr("Get LibreOffice"), ToolAction::GetLibre))) {
                    let w = p.text_width(label, &name).ceil() + 2.0 * CHIP_PAD;
                    if x + w > inner.x + inner.w {
                        (x, y) = (inner.x, y + CHIP_H + 6.0);
                    }
                    button(p, RectF { x, y, w, h: CHIP_H }, None, label, action, hits);
                    x += w + 6.0;
                }
            }
            Work::Running { to, part, kind, files, .. } => {
                p.text(&called(*kind, files), line(0.0), &name);
                let how_far = trf("To {}  ·  {}%", &[&to.label(), &((part * 100.0) as u32)]);
                p.text(trouble.unwrap_or(&how_far), line(20.0), &soft);
                p.progress(RectF { y: inner.y + 50.0, h: 6.0, ..inner }, *part, theme.accent);
                let label = tr("Cancel");
                button(p, RectF { w: fit(p, label, 86.0).min(foot.w), ..foot }, None, label, ToolAction::Cancel, hits);
            }
            Work::Done(o) => {
                corner(p, r, GLYPH_CLOSE, 11.0, ToolAction::Clear, hits);
                p.text(&made_text(&o.made), line(0.0), &name);
                p.text(trouble.unwrap_or(&rest_text(o)), line(20.0), &soft);
                let w = (foot.w - GAP) / 2.0;
                button(p, RectF { w, ..foot }, Some(GLYPH_FOLDER), tr("Show it"), ToolAction::Show, hits);
                button(p, RectF { x: foot.x + w + GAP, w, ..foot }, None, tr("More files"), ToolAction::Choose, hits);
            }
        }
    }
}

fn draw_shot_thumb(
    p: &mut Painter,
    row: RectF,
    tw: f32,
    i: usize,
    bmp: &ID2D1Bitmap1,
    size: (u32, u32),
    theme: &crate::config::Theme,
    hits: &mut Vec<HitRegion>,
) {
    let cell = RectF { x: row.x + i as f32 * (tw + GAP), w: tw, ..row };
    p.round_rect(cell, 8.0, faint(theme.text, TILE_ALPHA));
    p.image(bmp, fitted(size, cell.inset(3.0)), 5.0);
    hits.push(HitRegion { rect: cell, action: Action::Tool(ToolAction::OpenShot(i)), drag: false });
}

#[allow(dead_code)]
fn _keep_path(_: &PathBuf) {}
