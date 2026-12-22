//! Rendering and card hit-geometry helpers for `NotifPanel`.

use super::actions::{Access, now_unix_ms};
use super::panel::{NotifAction, NotifPanel, NotifTab};
use super::store::NotifItem;
use crate::clipboard::panel::relative_time;
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 24.0;
pub(super) const GROUP_H: f32 = 22.0;
pub(super) const ITEM_H: f32 = 54.0;
pub(super) const GAP: f32 = 6.0;
pub(super) const WHEEL_STEP: f32 = 48.0;
pub(super) const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const GLYPH_BELL: char = '\u{EA8F}';
const GLYPH_CLOSE: char = '\u{E711}';
const GLYPH_MUTE: char = '\u{E7ED}';
/// The sending app's picture in a notification's row (DIP).
const APP_ICON: f32 = 28.0;
/// Shown until the app's picture is ready, or when it has none.
const GLYPH_NOTE: char = '\u{EA8F}';

/// A card in view as last drawn: all of it, and the part the list shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Card {
    pub(super) id: u32,
    pub(super) whole: RectF,
    pub(super) seen: RectF,
}

/// The card a press at (`x`, `y`) may swipe: in its shown part, and not on
/// its buttons (placed by the whole card, scrolled partly out of view or not).
pub(super) fn card_at(cards: &[Card], x: f32, y: f32) -> Option<Card> {
    cards
        .iter()
        .copied()
        .find(|c| c.seen.contains(x, y) && !card_buttons(c.whole).iter().any(|b| b.contains(x, y)))
}

/// A card's mute and close buttons, at its top right.
pub(super) fn card_buttons(r: RectF) -> [RectF; 2] {
    let at = |from_right: f32| RectF { x: r.x + r.w - from_right, y: r.y + 4.0, w: 26.0, h: 26.0 };
    [at(58.0), at(30.0)]
}

/// Total height of the grouped list.
pub fn list_height(groups: &[(String, Vec<&NotifItem>)]) -> f32 {
    groups.iter().map(|(_, v)| GROUP_H + v.len() as f32 * (ITEM_H + GAP)).sum()
}

impl NotifPanel {
    pub(super) fn draw_panel(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        // Only what this drawing shows can be pressed.
        self.cards.clear();
        if self.tab == NotifTab::Live && self.draw_access(p, area, hits) {
            return;
        }
        let count = if self.tab == NotifTab::History { self.history.items.len() } else { self.store.items.len() };
        self.draw_head(p, RectF { h: HEAD_H, ..area }, count, hits);
        let list = RectF { y: area.y + HEAD_H + 8.0, h: area.h - HEAD_H - 8.0, ..area };
        if self.tab == NotifTab::History {
            return self.draw_history(p, list, hits);
        }
        let groups = self.store.grouped();
        if groups.is_empty() {
            return self.draw_message(
                p,
                list,
                tr("You're all caught up"),
                tr("New notifications from your apps show up here"),
            );
        }
        self.scroll = self.scroll.clamp(0.0, (list_height(&groups) - list.h).max(0.0));
        crate::ui::scroll::report(list, self.scroll, list_height(&groups), false, WHEEL_STEP);
        let now = now_unix_ms();
        let theme = p.theme.clone();
        p.push_clip(list);
        let mut y = list.y - self.scroll;
        for (app, items) in &groups {
            let st = TextStyle { size: 11.5, weight: 600, color: theme.subtext, ..TextStyle::default() };
            p.text(app, RectF { x: list.x + 4.0, y, w: list.w - 8.0, h: GROUP_H }, &st);
            y += GROUP_H;
            for it in items {
                let r = RectF { x: list.x, y, w: list.w, h: ITEM_H };
                if r.y + r.h >= list.y && r.y <= list.y + list.h {
                    self.draw_item(p, r, it, now, hits);
                    let top = r.y.max(list.y);
                    let seen = RectF { y: top, h: (r.y + r.h).min(list.y + list.h) - top, ..r };
                    self.cards.push(Card { id: it.id, whole: r, seen });
                }
                y += ITEM_H + GAP;
            }
        }
        p.pop_clip();
        // Rows scrolled out of view must not take clicks.
        hits.retain(|h| {
            !matches!(
                h.action,
                Action::Notif(NotifAction::Open(_) | NotifAction::Dismiss(_) | NotifAction::Mute(_))
            ) || (h.rect.y + h.rect.h > list.y && h.rect.y < list.y + list.h)
        });
    }

    fn draw_access(&self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) -> bool {
        match self.access {
            Access::NoIdentity => {
                self.draw_message(
                    p,
                    RectF { h: area.h - 40.0, ..area },
                    tr("Notifications need your permission"),
                    tr("Windows asks once; Valtro then restarts"),
                );
                let accent = p.theme.accent;
                let ink = Rgba(0x10, 0x10, 0x12, 0xFF);
                let st = TextStyle { size: 12.5, weight: 700, color: ink, align: Align::Center, ..TextStyle::default() };
                let label = tr("Set up");
                let bw = (p.text_width(label, &st).ceil() + 28.0).max(92.0);
                let b = RectF { x: area.x + (area.w - bw) / 2.0, y: area.y + area.h / 2.0 + 24.0, w: bw, h: 30.0 };
                p.round_rect(b, 15.0, accent);
                p.text(label, b, &st);
                hits.push(HitRegion { rect: b, action: Action::Notif(NotifAction::SetUp), drag: false });
                true
            }
            Access::SettingUp => {
                self.draw_message(p, area, tr("Setting up"), tr("Say Yes when Windows asks"));
                true
            }
            Access::Denied => {
                self.draw_message(
                    p,
                    area,
                    tr("Notification access is off"),
                    tr("Allow it in Windows Settings › Privacy & security › Notifications"),
                );
                true
            }
            Access::Waiting | Access::Allowed => false,
        }
    }

    fn draw_message(&self, p: &mut Painter, r: RectF, title: &str, sub: &str) {
        let theme = p.theme.clone();
        let mid = r.y + r.h / 2.0;
        p.icon(GLYPH_BELL, RectF { y: mid - 46.0, h: 30.0, ..r }, 22.0, theme.subtext);
        let t = TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.text(title, RectF { y: mid - 10.0, h: 20.0, ..r }, &t);
        let s = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        p.text(sub, RectF { y: mid + 12.0, h: 18.0, ..r }, &s);
    }

    fn draw_head(&self, p: &mut Painter, r: RectF, count: usize, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let mut x = r.x;
        for (tab, label) in [(NotifTab::Live, tr("Live")), (NotifTab::History, tr("History"))] {
            let active = self.tab == tab;
            let st = TextStyle {
                size: 11.5,
                weight: if active { 700 } else { 500 },
                color: if active { theme.text } else { theme.subtext },
                align: Align::Center,
                ..TextStyle::default()
            };
            let w = (p.text_width(label, &st).ceil() + 20.0).max(52.0);
            let pill = RectF { x, y: r.y, w, h: r.h };
            let bg = if active { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x36) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12) };
            p.round_rect(pill, r.h / 2.0, bg);
            p.text(label, pill, &st);
            hits.push(HitRegion { rect: pill, action: Action::Notif(NotifAction::Tab(tab)), drag: false });
            x += w + 6.0;
        }
        let c = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        p.text(&count.to_string(), RectF { x: x + 4.0, w: 36.0, ..r }, &c);
        if count == 0 {
            return;
        }
        let (label, least, fg, bg) = if self.is_clear_armed() {
            (tr("Clear all?"), 84.0, DANGER, Rgba(DANGER.0, DANGER.1, DANGER.2, 0x33))
        } else {
            (tr("Clear all"), 72.0, theme.subtext, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14))
        };
        let st = TextStyle { size: 11.5, weight: 600, color: fg, align: Align::Center, ..TextStyle::default() };
        let w = (p.text_width(label, &st).ceil() + 22.0).max(least);
        let b = RectF { x: r.x + r.w - w, w, ..r };
        p.round_rect(b, r.h / 2.0, bg);
        p.text(label, b, &st);
        hits.push(HitRegion { rect: b, action: Action::Notif(NotifAction::DismissAll), drag: false });
    }

    fn draw_history(&mut self, p: &mut Painter, list: RectF, hits: &mut Vec<HitRegion>) {
        if self.history.items.is_empty() {
            return self.draw_message(p, list, tr("No notification history"), tr("Past notifications stay saved here until cleared"));
        }
        let total = self.history.items.len() as f32 * (ITEM_H + GAP);
        self.scroll = self.scroll.clamp(0.0, (total - list.h).max(0.0));
        crate::ui::scroll::report(list, self.scroll, total, false, WHEEL_STEP);
        let now = now_unix_ms();
        p.push_clip(list);
        let mut y = list.y - self.scroll;
        for it in &self.history.items {
            let r = RectF { x: list.x, y, w: list.w, h: ITEM_H };
            if r.y + r.h >= list.y && r.y <= list.y + list.h {
                self.draw_item_row(p, r, it, now, true, hits);
            }
            y += ITEM_H + GAP;
        }
        p.pop_clip();
        hits.retain(|h| {
            !matches!(h.action, Action::Notif(NotifAction::Open(_) | NotifAction::RemoveHistory(..) | NotifAction::Mute(_)))
                || (h.rect.y + h.rect.h > list.y && h.rect.y < list.y + list.h)
        });
    }

    fn draw_item(&self, p: &mut Painter, r: RectF, it: &NotifItem, now: i64, hits: &mut Vec<HitRegion>) {
        self.draw_item_row(p, r, it, now, false, hits);
    }

    fn draw_item_row(&self, p: &mut Painter, r: RectF, it: &NotifItem, now: i64, is_history: bool, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        // A card being swiped follows the pointer.
        let r = match (!is_history).then(|| self.swipe.filter(|s| s.id() == it.id)).flatten() {
            Some(s) => RectF { x: r.x + s.offset(), ..r },
            None => r,
        };
        p.round_rect(r, 12.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x12));
        hits.push(HitRegion { rect: r, action: Action::Notif(NotifAction::Open(it.id)), drag: false });
        // The app's own picture says who sent it (#24).
        let pic = RectF { x: r.x + 12.0, y: r.y + (r.h - APP_ICON) / 2.0, w: APP_ICON, h: APP_ICON };
        match crate::ui::app_icons::get(&it.aumid) {
            Some(bmp) => p.scaled_image(&bmp, pic),
            None => p.icon(GLYPH_NOTE, pic, 16.0, theme.subtext),
        }
        let x = pic.x + pic.w + 10.0;
        let w = r.x + r.w - 94.0 - x;
        let title = TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(&it.title, RectF { x, y: r.y + 8.0, w, h: 18.0 }, &title);
        let body = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        let line = it.body.lines().next().unwrap_or("");
        p.text(line, RectF { x, y: r.y + 28.0, w, h: 18.0 }, &body);
        let age = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        p.text(&relative_time(now, it.at_ms), RectF { x: r.x + r.w - 94.0, y: r.y + 8.0, w: 30.0, h: 18.0 }, &age);
        let [mute, close] = card_buttons(r);
        p.icon(GLYPH_MUTE, mute, 11.0, theme.subtext);
        hits.push(HitRegion { rect: mute, action: Action::Notif(NotifAction::Mute(it.id)), drag: false });
        p.icon(GLYPH_CLOSE, close, 10.0, theme.subtext);
        let rm = if is_history { NotifAction::RemoveHistory(it.id, it.at_ms) } else { NotifAction::Dismiss(it.id) };
        hits.push(HitRegion { rect: close, action: Action::Notif(rm), drag: false });
    }
}
