//! Rendering and click hit-testing for transient and persistent island popups.

use super::{PopupContent, PopupKind, popup_content};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::{RectF, SizeClass};
use crate::ui::painter::{Align, Painter, TextStyle};

const ALARM_RED: Rgba = Rgba(0xEF, 0x44, 0x44, 0xE8);
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const BTN_H: f32 = 28.0;
const TIMER_BTN_W: f32 = 76.0;
const SNOOZE_BTN_W: f32 = 44.0;
const REMINDER_OFF_W: f32 = 72.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PopupClick {
    OpenApp(String),
    OpenPhone,
    OpenWidgets,
    OpenCalendar,
    OpenFile(String),
    AnswerCall,
    DeclineCall,
    StopTimer,
    DismissReminder(String),
    SnoozeReminder(String),
    Dismiss,
}

pub fn call_buttons(r: RectF) -> (RectF, RectF) {
    let cy = r.y + (r.h - BTN_H) / 2.0;
    let dec = RectF { x: r.x + r.w - 40.0, y: cy, w: BTN_H, h: BTN_H };
    let ans = RectF { x: dec.x - 34.0, y: cy, w: BTN_H, h: BTN_H };
    (ans, dec)
}

pub fn timer_button(r: RectF) -> RectF {
    let cy = r.y + (r.h - BTN_H) / 2.0;
    RectF { x: r.x + r.w - TIMER_BTN_W - 12.0, y: cy, w: TIMER_BTN_W, h: BTN_H }
}

pub fn reminder_buttons(r: RectF) -> (RectF, RectF) {
    let cy = r.y + (r.h - BTN_H) / 2.0;
    let off = RectF { x: r.x + r.w - REMINDER_OFF_W - 12.0, y: cy, w: REMINDER_OFF_W, h: BTN_H };
    let snooze = RectF { x: off.x - SNOOZE_BTN_W - 6.0, y: cy, w: SNOOZE_BTN_W, h: BTN_H };
    (snooze, off)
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

fn tail_width(k: &PopupKind) -> f32 {
    match k {
        PopupKind::MobileCall { .. } => 72.0,
        PopupKind::Timer { .. } => TIMER_BTN_W + 8.0,
        PopupKind::Reminder { .. } => SNOOZE_BTN_W + REMINDER_OFF_W + 14.0,
        _ => 0.0,
    }
}

/// Natural inner width (DIP, excluding shoulders) needed so `k`'s popup text fits unclipped.
pub fn fit_width(measure: impl Fn(&str, &TextStyle) -> f32, k: &PopupKind) -> f32 {
    let c = popup_content(k);
    if k.size() == SizeClass::Level {
        let word = TextStyle { size: 12.5, weight: 600, align: Align::Right, ..TextStyle::default() };
        let dw = measure(&c.detail, &word).ceil() + 2.0;
        let mid = if c.level.is_some() { 96.0 } else { measure(&c.title, &TextStyle { align: Align::Left, ..word }).ceil() + 4.0 };
        return (12.0 + 20.0 + 10.0 + mid + 8.0 + dw.max(46.0) + 16.0).ceil();
    }
    let title = TextStyle { size: 13.0, weight: 600, ellipsis: true, ..TextStyle::default() };
    let sub = TextStyle { size: 12.0, weight: 400, ellipsis: true, ..TextStyle::default() };
    let tw = measure(&c.title, &title).ceil().max(measure(&c.detail, &sub).ceil());
    (64.0 + tw + tail_width(k) + 20.0).ceil()
}

pub fn draw(p: &mut Painter, r: RectF, k: &PopupKind) {
    let c = popup_content(k);
    if k.size() == SizeClass::Level {
        return draw_small(p, r, &c);
    }
    let theme = p.theme.clone();
    let is_alarm = matches!(k, PopupKind::Timer { .. } | PopupKind::Reminder { .. });
    let accent = if matches!(k, PopupKind::Error(_) | PopupKind::UpdateError(_)) || is_alarm {
        Rgba(0xFF, 0x6B, 0x6B, 0xFF)
    } else if matches!(k, PopupKind::ChargeLimit { .. }) {
        Rgba(0x30, 0xD1, 0x58, 0xFF)
    } else {
        theme.accent
    };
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
    let tail_w = tail_width(k);
    let text_w = (r.x + r.w - 16.0 - tail_w - text_x).max(40.0);
    let title = TextStyle { size: 13.0, weight: 600, color: theme.text, ellipsis: true, ..TextStyle::default() };
    let sub = TextStyle { size: 12.0, weight: 400, color: theme.subtext, ellipsis: true, ..TextStyle::default() };
    p.text(&c.title, RectF { x: text_x, y: r.y + 10.0, w: text_w, h: 20.0 }, &title);
    p.text(&c.detail, RectF { x: text_x, y: r.y + 30.0, w: text_w, h: 18.0 }, &sub);
    match k {
        PopupKind::MobileCall { .. } => {
            let (ans, dec) = call_buttons(r);
            p.round_rect(ans, 14.0, Rgba(0x22, 0xC5, 0x5E, 0xDC));
            p.icon('\u{E717}', ans, 13.0, WHITE);
            p.round_rect(dec, 14.0, Rgba(0xEF, 0x44, 0x44, 0xDC));
            p.icon('\u{E778}', dec, 13.0, WHITE);
        }
        PopupKind::Timer { .. } => {
            let btn = timer_button(r);
            p.round_rect(btn, btn.h / 2.0, ALARM_RED);
            p.text(tr("Turn off"), btn, &TextStyle { size: 11.5, weight: 700, color: WHITE, align: Align::Center, ..TextStyle::default() });
        }
        PopupKind::Reminder { .. } => {
            let (snooze, off) = reminder_buttons(r);
            p.round_rect(snooze, snooze.h / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x22));
            p.text("+5m", snooze, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
            p.round_rect(off, off.h / 2.0, ALARM_RED);
            p.text(tr("Turn off"), off, &TextStyle { size: 11.5, weight: 700, color: WHITE, align: Align::Center, ..TextStyle::default() });
        }
        _ => {}
    }
}

pub fn hit_popup(r: RectF, k: &PopupKind, x: f32, y: f32) -> Option<PopupClick> {
    match k {
        PopupKind::Notification { aumid, .. } if !aumid.is_empty() => Some(PopupClick::OpenApp(aumid.clone())),
        PopupKind::MobileNotif { .. } => Some(PopupClick::OpenPhone),
        PopupKind::MobileFile { path, .. } => Some(PopupClick::OpenFile(path.clone())),
        PopupKind::Timer { .. } => Some(if timer_button(r).contains(x, y) { PopupClick::StopTimer } else { PopupClick::OpenWidgets }),
        PopupKind::Reminder { what, .. } => {
            let (snooze, off) = reminder_buttons(r);
            if off.contains(x, y) {
                Some(PopupClick::DismissReminder(what.clone()))
            } else if snooze.contains(x, y) {
                Some(PopupClick::SnoozeReminder(what.clone()))
            } else {
                Some(PopupClick::OpenCalendar)
            }
        }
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
        PopupKind::ChargeLimit { .. } => Some(PopupClick::Dismiss),
        _ => None,
    }
}
