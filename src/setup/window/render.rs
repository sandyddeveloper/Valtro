//! Setup wizard pages, version check, outcome formatting, and Direct2D rendering.

use std::path::PathBuf;

use super::super::identity::Outcome;
use super::super::install;
use crate::config::{Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::settings::widgets::{self, switch};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) const W: f32 = 520.0;
pub(super) const H: f32 = 372.0;
const PAD: f32 = 28.0;
const LINE: f32 = 18.0;
/// The first Windows 10 build with full WinRT/Composition support (2004).
const WINDOWS_10_2004: u32 = 19041;
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const INK: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);

fn faint(a: u8) -> Rgba {
    Rgba(0xFF, 0xFF, 0xFF, a)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Install { dir: PathBuf, notifications: bool },
    Remove { dir: PathBuf, data: bool },
    /// What is being done.
    Busy(&'static str),
    /// Title and what to know; the app runs, or is gone.
    Done(String, String),
    Trouble(String),
}

impl Page {
    pub fn install() -> Page {
        if build() < WINDOWS_10_2004 {
            return Page::Trouble(tr("Valtro needs Windows 10 (2004) or later.").into());
        }
        Page::Install { dir: install::default_dir(), notifications: true }
    }

    pub fn remove(dir: PathBuf) -> Page {
        Page::Remove { dir, data: false }
    }

    /// The main button, if there is one.
    fn button(&self) -> Option<&'static str> {
        match self {
            Page::Install { .. } => Some(tr("Install")),
            Page::Remove { .. } => Some(tr("Remove")),
            Page::Busy(_) => None,
            Page::Done(..) | Page::Trouble(_) => Some(tr("Close")),
        }
    }
}

pub(super) fn build() -> u32 {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    let _ = unsafe { RtlGetVersion(&mut v) };
    v.dwBuildNumber
}

pub(super) fn installed_page(done: Result<Option<Outcome>, String>) -> Page {
    let how = tr("Rest the pointer on the island at the top of the screen to open it. It starts with Windows; that and everything else is in its Settings.");
    let later = |why: &str| format!("{how}\n\n{}", trf("Notifications aren't set up: {}. You can do it later in the Notifications tab.", &[&why]));
    let running = || tr("Valtro is running").to_string();
    match done {
        Ok(None | Some(Outcome::Done)) => Page::Done(running(), how.into()),
        Ok(Some(Outcome::Declined)) => Page::Done(running(), later(tr("permission wasn't given"))),
        Ok(Some(Outcome::Failed(e))) => Page::Done(running(), later(e.trim().trim_end_matches('.'))),
        Err(e) => Page::Trouble(e),
    }
}

pub(super) fn removed_page(done: Result<(), String>, data: bool) -> Page {
    match done {
        Ok(()) if data => Page::Done(tr("Valtro is removed").into(), tr("Its settings and history are gone too.").into()),
        Ok(()) => Page::Done(tr("Valtro is removed").into(), tr("Its settings are kept for the next time.").into()),
        Err(e) => Page::Trouble(e),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::setup) enum Hit {
    Main,
    Folder,
    Switch,
}

pub(super) fn theme() -> Theme {
    let accent = Theme::default().accent;
    Theme { text: WHITE, subtext: faint(0x9E), accent: Rgba(accent.0, accent.1, accent.2, 0xFF), ..Theme::default() }
}

pub(super) fn draw(p: &mut Painter, page: &Page, hits: &mut Vec<(RectF, Hit)>) {
    if !crate::render::GlassPolicy::host_backdrop_supported() {
        p.round_rect(RectF { x: 0.0, y: 0.0, w: W, h: H }, 0.0, Rgba(0x18, 0x18, 0x1C, 0xFF));
    }
    draw_head(p);
    let body = RectF { x: PAD, y: 100.0, w: W - 2.0 * PAD, h: H - 100.0 - 76.0 };
    match page {
        Page::Install { dir, notifications } => {
            draw_folder(p, RectF { h: 64.0, ..body }, &dir.to_string_lossy(), hits);
            let r = RectF { y: body.y + 72.0, h: 64.0, ..body };
            draw_switch(p, r, tr("Notifications in the island"), tr("Windows asks for your permission once"), *notifications, hits);
            note(p, tr("It starts with Windows, for this account only."));
        }
        Page::Remove { dir, data } => {
            draw_text(p, body, tr("Remove Valtro from this PC?"), &trf("It is in {}", &[&dir.display()]));
            let r = RectF { y: body.y + 84.0, h: 64.0, ..body };
            draw_switch(p, r, tr("Delete settings and history too"), tr("Clipboard history, screenshots and wallpapers"), *data, hits);
        }
        Page::Busy(what) => draw_text(p, body, tr("One moment"), what),
        Page::Done(title, text) => draw_text(p, body, title, text),
        Page::Trouble(text) => draw_text(p, body, tr("That didn't work"), text),
    }
    if let Some(label) = page.button() {
        let st = TextStyle { size: 13.5, weight: 700, color: INK, align: Align::Center, ..TextStyle::default() };
        let w = (p.text_width(label, &st).ceil() + 40.0).max(116.0);
        let b = RectF { x: W - PAD - w, y: H - 60.0, w, h: 36.0 };
        let accent = p.theme.accent;
        p.round_rect(b, 18.0, accent);
        p.text(label, b, &st);
        hits.push((b, Hit::Main));
    }
}

fn draw_head(p: &mut Painter) {
    crate::ui::valtro::draw_badge(p, RectF { x: PAD, y: 26.0, w: 46.0, h: 46.0 });
    let title = TextStyle { size: 22.0, weight: 700, color: WHITE, ..TextStyle::default() };
    p.text("Valtro", RectF { x: PAD + 60.0, y: 24.0, w: 280.0, h: 28.0 }, &title);
    let sub = TextStyle { size: 12.0, color: faint(0x96), ..TextStyle::default() };
    p.text(&trf("Version {}", &[&env!("CARGO_PKG_VERSION")]), RectF { x: PAD + 60.0, y: 54.0, w: 280.0, h: 18.0 }, &sub);
}

fn draw_text(p: &mut Painter, r: RectF, title: &str, text: &str) {
    let t = TextStyle { size: 16.0, weight: 700, color: WHITE, ..TextStyle::default() };
    p.text(title, RectF { h: 24.0, ..r }, &t);
    let st = TextStyle { size: 13.0, color: faint(0xC0), ellipsis: false, ..TextStyle::default() };
    let mut y = r.y + 30.0;
    for part in text.lines() {
        let lines = (p.text_width(part, &st) * 1.04 / r.w).ceil().max(1.0);
        p.text(part, RectF { y, h: lines * LINE, ..r }, &st);
        y += lines * LINE;
    }
}

fn note(p: &mut Painter, text: &str) {
    let st = TextStyle { size: 12.0, color: faint(0x96), ..TextStyle::default() };
    p.text(text, RectF { x: PAD, y: H - 52.0, w: W - 2.0 * PAD - 130.0, h: 20.0 }, &st);
}

/// A card with a label and what stands under it, as in Settings.
fn card(p: &mut Painter, r: RectF, label: &str, text: &str, room: f32) {
    widgets::card(p, r);
    let st = TextStyle { size: 13.5, weight: 600, color: WHITE, ..TextStyle::default() };
    p.text(label, RectF { x: r.x + 18.0, y: r.y + 12.0, w: r.w - 36.0 - room, h: 20.0 }, &st);
    let st = TextStyle { size: 11.5, color: faint(0x96), ..TextStyle::default() };
    p.text(text, RectF { x: r.x + 18.0, y: r.y + 33.0, w: r.w - 36.0 - room, h: 18.0 }, &st);
}

fn draw_folder(p: &mut Painter, r: RectF, dir: &str, hits: &mut Vec<(RectF, Hit)>) {
    let st = TextStyle { size: 12.0, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
    let w = (p.text_width(tr("Change"), &st).ceil() + 28.0).max(78.0);
    card(p, r, tr("Folder"), dir, w + 12.0);
    let b = RectF { x: r.x + r.w - 18.0 - w, y: r.y + 17.0, w, h: 30.0 };
    p.round_rect(b, 15.0, faint(0x1C));
    p.text(tr("Change"), b, &st);
    hits.push((b, Hit::Folder));
}

fn draw_switch(p: &mut Painter, r: RectF, label: &str, text: &str, on: bool, hits: &mut Vec<(RectF, Hit)>) {
    card(p, r, label, text, 60.0);
    switch(p, r.x + r.w - 18.0, r.y + r.h / 2.0, on);
    hits.push((r, Hit::Switch));
}
