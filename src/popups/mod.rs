//! Transient HUD popups (volume, brightness, mic, caps lock, radio events, notifications, reminders).

pub mod osd;
pub mod sources;
#[cfg(test)]
mod tests;
pub mod volume_keys;

use std::collections::VecDeque;
use std::mem::discriminant;

use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::{RectF, SizeClass};
use crate::ui::painter::{Align, Painter, TextStyle};

/// Kinds of transient island popups.
#[derive(Clone, Debug, PartialEq)]
pub enum PopupKind {
    Volume { level: f32, muted: bool },
    Mic(bool),
    Caps(bool),
    Brightness(u8),
    Bluetooth { name: String, battery: Option<u8> },
    BluetoothGone { name: String },
    Wifi { name: String, connected: bool },
    Error(String),
    Timer { minutes: u32 },
    Reminder { what: String, when: String },
    Notification { app: String, title: String, aumid: String },
    MobileCall { caller: String, number: String, active: bool, hfp_ready: bool },
    MobileNotif { app: String, title: String, body: String },
    MobileFile { name: String, path: String },
    Note { glyph: char, title: String, detail: String },
}

const ERROR_MS: u64 = 5000;
const TIMER_MS: u64 = 8000;
pub(crate) const REMINDER_MS: u64 = 12_000;
const LONG_MS: u64 = 3000;
const CALL_MS: u64 = 25_000;

impl PopupKind {
    fn duration(&self, configured: u64) -> u64 {
        match self {
            PopupKind::Error(_) => ERROR_MS,
            PopupKind::Timer { .. } => TIMER_MS,
            PopupKind::Reminder { .. } => REMINDER_MS,
            PopupKind::MobileCall { active: false, .. } => CALL_MS,
            PopupKind::MobileCall { active: true, .. }
            | PopupKind::MobileNotif { .. }
            | PopupKind::MobileFile { .. }
            | PopupKind::Bluetooth { .. }
            | PopupKind::BluetoothGone { .. }
            | PopupKind::Wifi { .. }
            | PopupKind::Notification { .. }
            | PopupKind::Note { .. } => LONG_MS,
            _ => configured,
        }
    }

    pub fn size(&self) -> SizeClass {
        match self {
            PopupKind::Volume { .. } | PopupKind::Brightness(_) | PopupKind::Mic(_) | PopupKind::Caps(_) => SizeClass::Level,
            PopupKind::Bluetooth { .. }
            | PopupKind::BluetoothGone { .. }
            | PopupKind::Wifi { .. }
            | PopupKind::Error(_)
            | PopupKind::Timer { .. }
            | PopupKind::Reminder { .. }
            | PopupKind::Notification { .. }
            | PopupKind::MobileCall { .. }
            | PopupKind::MobileNotif { .. }
            | PopupKind::MobileFile { .. }
            | PopupKind::Note { .. } => SizeClass::Popup,
        }
    }

    pub fn doubles_windows(&self) -> bool {
        matches!(self, PopupKind::Volume { .. } | PopupKind::Brightness(_))
    }

    pub fn can_wait(&self) -> bool {
        matches!(self, PopupKind::Reminder { .. })
    }

    fn same_variant(&self, other: &PopupKind) -> bool {
        discriminant(self) == discriminant(other) && (!self.can_wait() || self == other)
    }
}

/// FIFO queue with in-place replacement for transient island popups.
#[derive(Default)]
pub struct PopupQueue {
    showing: Option<(PopupKind, u64)>,
    waiting: VecDeque<(PopupKind, u64)>,
}

impl PopupQueue {
    pub fn push(&mut self, k: PopupKind, now_ms: u64, duration_ms: u64) {
        let dur = k.duration(duration_ms);
        if let Some((cur, deadline)) = &mut self.showing {
            if cur.same_variant(&k) {
                *cur = k;
                *deadline = now_ms + dur;
                return;
            }
        } else {
            self.showing = Some((k, now_ms + dur));
            return;
        }
        if let Some(slot) = self.waiting.iter_mut().find(|(w, _)| w.same_variant(&k)) {
            *slot = (k, dur);
        } else {
            self.waiting.push_back((k, dur));
        }
    }

    pub fn current(&mut self, now_ms: u64) -> Option<&PopupKind> {
        while let Some((_, deadline)) = self.showing {
            if now_ms < deadline {
                break;
            }
            self.showing = self.waiting.pop_front().map(|(k, d)| (k, deadline + d));
        }
        self.showing.as_ref().map(|(k, _)| k)
    }

    pub fn deadline(&self) -> Option<u64> {
        self.showing.as_ref().map(|(_, d)| *d)
    }

    pub fn clear(&mut self) -> Vec<PopupKind> {
        self.showing = None;
        self.waiting.drain(..).map(|(k, _)| k).filter(PopupKind::can_wait).collect()
    }
}

/// Resolved presentation attributes for rendering any `PopupKind`.
#[derive(Clone, Debug, PartialEq)]
pub struct PopupContent {
    pub glyph: char,
    pub title: String,
    pub detail: String,
    pub level: Option<f32>,
    pub muted: bool,
}

fn on_off(b: bool) -> String {
    if b { tr("On").into() } else { tr("Off").into() }
}

pub fn popup_content(k: &PopupKind) -> PopupContent {
    let (glyph, title, detail, level) = match k {
        PopupKind::Volume { level, muted } => {
            let glyph = match (*muted, *level) {
                (true, _) => '\u{E74F}',
                (_, l) if l < 0.01 => '\u{E992}',
                (_, l) if l < 0.34 => '\u{E993}',
                (_, l) if l < 0.67 => '\u{E994}',
                _ => '\u{E995}',
            };
            let detail = if *muted { tr("Muted").into() } else { format!("{}%", (level * 100.0).round() as u32) };
            (glyph, tr("Volume").into(), detail, Some(*level))
        }
        PopupKind::Mic(muted) => {
            let glyph = if *muted { '\u{EC54}' } else { '\u{E720}' };
            (glyph, tr("Microphone").into(), if *muted { tr("Muted").into() } else { tr("On").into() }, None)
        }
        PopupKind::Caps(on) => ('\u{E765}', tr("Caps Lock").into(), on_off(*on), None),
        PopupKind::Brightness(b) => ('\u{E706}', tr("Brightness").into(), format!("{b}%"), Some(*b as f32 / 100.0)),
        PopupKind::Bluetooth { name, battery } => {
            let detail = match battery {
                Some(b) => format!("{} · {b}%", tr("Connected")),
                None => tr("Connected").into(),
            };
            ('\u{E702}', name.clone(), detail, None)
        }
        PopupKind::BluetoothGone { name } => ('\u{E702}', name.clone(), tr("Disconnected").into(), None),
        PopupKind::Wifi { name, connected } => {
            let word = if *connected { tr("Connected") } else { tr("Disconnected") };
            ('\u{E701}', name.clone(), word.into(), None)
        }
        PopupKind::Error(msg) => ('\u{E783}', tr("Settings error").into(), msg.clone(), None),
        PopupKind::Timer { minutes } => ('\u{E916}', tr("Time's up").into(), trf("Your {} minute timer", &[minutes]), None),
        PopupKind::Reminder { what, when } => ('\u{E787}', what.clone(), when.clone(), None),
        PopupKind::Notification { app, title, .. } => ('\u{EA8F}', app.clone(), title.clone(), None),
        PopupKind::MobileCall { caller, number, active, hfp_ready } => {
            let who = if caller.is_empty() { number.clone() } else { caller.clone() };
            let detail = match (*active, *hfp_ready) {
                (true, true) => tr("On call · BT voice").into(),
                (true, false) => tr("Call active on phone").into(),
                (false, true) => tr("Incoming · BT voice ready").into(),
                (false, false) => tr("Incoming call on phone").into(),
            };
            ('\u{E717}', who, detail, None)
        }
        PopupKind::MobileNotif { app, title, body } => {
            let line = if body.is_empty() { title.clone() } else { format!("{title}: {body}") };
            ('\u{E8EA}', app.clone(), line, None)
        }
        PopupKind::MobileFile { name, .. } => ('\u{E8E5}', tr("Received from phone").into(), format!("{name} · {}", tr("Open")), None),
        PopupKind::Note { glyph, title, detail } => (*glyph, title.clone(), detail.clone(), None),
    };
    let muted = matches!(k, PopupKind::Volume { muted: true, .. });
    PopupContent { glyph, title, detail, level, muted }
}

fn draw_small(p: &mut Painter, r: RectF, c: &PopupContent) {
    let theme = p.theme.clone();
    let icon = RectF { x: r.x + 12.0, y: r.y, w: 20.0, h: r.h };
    p.icon(c.glyph, icon, 15.0, theme.text);
    let word = TextStyle { size: 12.5, weight: 600, color: theme.text, align: Align::Right, ..TextStyle::default() };
    let (left, right) = (icon.x + icon.w + 10.0, r.x + r.w - 16.0);
    let word_w = (p.text_width(&c.detail, &word).ceil() + 2.0).clamp(46.0, (right - left) / 2.0);
    p.text(&c.detail, RectF { x: right - word_w, y: r.y, w: word_w, h: r.h }, &word);
    let rest = RectF { x: left, y: r.y, w: right - word_w - 8.0 - left, h: r.h };
    match c.level {
        Some(level) => {
            let color = if c.muted { theme.subtext } else { theme.accent };
            p.progress(RectF { y: r.y + (r.h - 5.0) / 2.0, h: 5.0, ..rest }, level, color);
        }
        None => p.text(&c.title, rest, &TextStyle { align: Align::Left, ..word }),
    }
}

pub fn draw(p: &mut Painter, r: RectF, k: &PopupKind) {
    let c = popup_content(k);
    if k.size() == SizeClass::Level {
        return draw_small(p, r, &c);
    }
    let theme = p.theme.clone();
    let accent = if matches!(k, PopupKind::Error(_)) { Rgba(0xFF, 0x6B, 0x6B, 0xFF) } else { theme.accent };
    let tile = RectF { x: r.x + 12.0, y: r.y + (r.h - 40.0) / 2.0, w: 40.0, h: 40.0 };
    let app = match k {
        PopupKind::Notification { aumid, .. } => crate::ui::app_icons::get(aumid),
        _ => None,
    };
    match app {
        Some(bmp) => p.scaled_image(&bmp, RectF { x: tile.x + 4.0, y: tile.y + 4.0, w: 32.0, h: 32.0 }),
        None => {
            p.round_rect(tile, 12.0, Rgba(accent.0, accent.1, accent.2, 0x2E));
            p.icon(c.glyph, tile, 18.0, accent);
        }
    }
    let text_x = tile.x + tile.w + 12.0;
    let tail_w = if matches!(k, PopupKind::MobileCall { .. }) { 72.0 } else { 0.0 };
    let text_w = (r.x + r.w - 16.0 - tail_w - text_x).max(40.0);
    let title = TextStyle { size: 13.0, weight: 600, color: theme.text, ..TextStyle::default() };
    let sub = TextStyle { size: 12.0, weight: 400, color: theme.subtext, ..TextStyle::default() };
    p.text(&c.title, RectF { x: text_x, y: r.y + 10.0, w: text_w, h: 20.0 }, &title);
    p.text(&c.detail, RectF { x: text_x, y: r.y + 30.0, w: text_w, h: 18.0 }, &sub);
    if let PopupKind::MobileCall { .. } = k {
        let (ans, dec) = call_buttons(r);
        p.round_rect(ans, 14.0, Rgba(0x22, 0xC5, 0x5E, 0xDC));
        p.icon('\u{E717}', ans, 13.0, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
        p.round_rect(dec, 14.0, Rgba(0xEF, 0x44, 0x44, 0xDC));
        p.icon('\u{E778}', dec, 13.0, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PopupClick {
    OpenApp(String),
    OpenPhone,
    OpenFile(String),
    AnswerCall,
    DeclineCall,
}

pub fn call_buttons(r: RectF) -> (RectF, RectF) {
    let cy = r.y + (r.h - 28.0) / 2.0;
    let dec = RectF { x: r.x + r.w - 40.0, y: cy, w: 28.0, h: 28.0 };
    let ans = RectF { x: dec.x - 34.0, y: cy, w: 28.0, h: 28.0 };
    (ans, dec)
}

pub fn hit_popup(r: RectF, k: &PopupKind, x: f32, y: f32) -> Option<PopupClick> {
    match k {
        PopupKind::Notification { aumid, .. } if !aumid.is_empty() => Some(PopupClick::OpenApp(aumid.clone())),
        PopupKind::MobileNotif { .. } => Some(PopupClick::OpenPhone),
        PopupKind::MobileFile { path, .. } => Some(PopupClick::OpenFile(path.clone())),
        PopupKind::MobileCall { .. } => {
            let (ans, dec) = call_buttons(r);
            if ans.contains(x, y) {
                Some(PopupClick::AnswerCall)
            } else if dec.contains(x, y) {
                Some(PopupClick::DeclineCall)
            } else {
                Some(PopupClick::OpenPhone)
            }
        }
        _ => None,
    }
}
