//! Transient HUD popups (volume, brightness, mic, caps lock, radio events, notifications, reminders).

pub mod osd;
mod render;
pub mod sources;
#[cfg(test)]
mod tests;
pub mod volume_keys;

use std::collections::VecDeque;
use std::mem::discriminant;

use crate::i18n::{tr, trf};
use crate::layout::SizeClass;

pub use render::{PopupClick, draw, fit_width, hit_popup};
#[cfg(test)]
pub use render::{call_buttons, reminder_buttons, timer_button};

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
    UpdateError(String),
    Timer { minutes: u32 },
    Reminder { what: String, when: String },
    Notification { app: String, title: String, aumid: String },
    MobileCall { caller: String, number: String, active: bool, hfp_ready: bool },
    MobileNotif { app: String, title: String, body: String },
    MobileFile { name: String, path: String },
    ChargeLimit { pct: u8 },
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
            PopupKind::Error(_) | PopupKind::UpdateError(_) => ERROR_MS,
            PopupKind::Timer { .. } => TIMER_MS,
            PopupKind::Reminder { .. } | PopupKind::ChargeLimit { .. } => REMINDER_MS,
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
            _ => SizeClass::Popup,
        }
    }

    pub fn doubles_windows(&self) -> bool {
        matches!(self, PopupKind::Volume { .. } | PopupKind::Brightness(_))
    }

    pub fn can_wait(&self) -> bool {
        matches!(self, PopupKind::Reminder { .. })
    }

    pub fn is_distraction(&self) -> bool {
        matches!(
            self,
            PopupKind::Notification { .. } | PopupKind::MobileNotif { .. } | PopupKind::MobileFile { .. }
                | PopupKind::Bluetooth { .. } | PopupKind::BluetoothGone { .. } | PopupKind::Wifi { .. }
        )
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

    pub fn remove_where<F: FnMut(&PopupKind) -> bool>(&mut self, now_ms: u64, mut pred: F) {
        if self.showing.as_ref().is_some_and(|(k, _)| pred(k)) {
            self.showing = self.waiting.pop_front().map(|(k, d)| (k, now_ms + d));
        }
        self.waiting.retain(|(k, _)| !pred(k));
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
        PopupKind::UpdateError(msg) => ('\u{E783}', tr("Update failed").into(), msg.clone(), None),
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
        PopupKind::ChargeLimit { pct } => ('\u{EBAA}', trf("Battery reached {}%", &[pct]), tr("Unplug charger to protect battery health").into(), None),
        PopupKind::Note { glyph, title, detail } => (*glyph, title.clone(), detail.clone(), None),
    };
    let muted = matches!(k, PopupKind::Volume { muted: true, .. });
    PopupContent { glyph, title, detail, level, muted }
}
