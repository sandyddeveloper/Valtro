//! Settings row rendering: switches, choices, sliders, themes, languages, and chips.

use super::super::apps;
use super::super::calendars;
use super::super::model::{Control, Row, chosen_language, languages, slider_toml};
use super::super::sounds;
use super::super::widgets::{self, INSET, Look, R_CARD, R_CONTROL, WHITE, faint, lit};
use super::cards::{draw_data, draw_phone_bridge, draw_setup_guide, draw_updates, labels, theme_name};
use super::{Hit, View};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) use super::cards::{row_card, row_height};

/// Between two settings' cards in a group.
pub(super) const ROW_GAP: f32 = 4.0;
/// A row: without a description, and with one.
pub(super) const ROW_H: f32 = 50.0;
pub(super) const ROW_DESC_H: f32 = 64.0;

/// A slider's track, and the room for its value to its left.
const SLIDER_W: f32 = 220.0;
const VALUE_W: f32 = 80.0;

/// Theme cards.
pub(super) const SWATCH_W: f32 = 104.0;
pub(super) const SWATCH_GAP: f32 = 14.0;
pub(super) const SWATCH_STEP: f32 = 76.0;

/// Language chips.
pub(super) const LANG_TOP: f32 = 60.0;
pub(super) const LANG_W: f32 = 130.0;
pub(super) const LANG_H: f32 = 42.0;
pub(super) const LANG_GAP: f32 = 10.0;
pub(super) const LANG_STEP: f32 = LANG_H + LANG_GAP;

impl View {
    /// How wide a row's control is, so its words stop short of it.
    fn control_w(&self, p: &Painter, row: &Row) -> f32 {
        match &row.control {
            Control::Toggle { .. } | Control::Panel(_) => {
                let st = TextStyle { size: 14.0, ..TextStyle::default() };
                let words = p.text_width(tr("On"), &st).max(p.text_width(tr("Off"), &st)).ceil();
                widgets::SWITCH_W + widgets::SWITCH_WORDS_GAP + words
            }
            Control::Choice { options, .. } if options.len() <= 4 => widgets::segments_width(p, &labels(options)),
            Control::Choice { .. } => 0.0,
            Control::Slider { .. } => SLIDER_W + VALUE_W,
            _ => 0.0,
        }
    }

    pub(super) fn draw_row(&self, p: &mut Painter, r: RectF, i: usize, row: &Row, hits: &mut Vec<(RectF, Hit)>) {
        let locked = row.disabled_by(&self.cfg);
        let look = if row.control.flips() && locked.is_none() { self.ptr.look(r) } else { Look::Idle };
        self.draw_label(p, r, row, locked);
        let mut ignored = Vec::new();
        let dst = if locked.is_some() { &mut ignored } else { hits };
        let cy = r.y + r.h / 2.0;
        let right = r.x + r.w - INSET;
        match &row.control {
            Control::Toggle { table, key, get } => {
                let on = get(&self.cfg);
                widgets::switch_at(p, right, cy, self.slid(table, key, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
                dst.push((r, Hit::Toggle(table, key, !on)));
            }
            Control::Panel(name) => {
                let on = self.cfg.panels.iter().any(|p| p == name);
                widgets::switch_at(p, right, cy, self.slid("panels", name, on), look);
                widgets::switch_words(p, right, cy, tr(if on { "On" } else { "Off" }));
                dst.push((r, Hit::Panel(name, !on)));
            }
            Control::Choice { table, key, options, get } => {
                let cur = get(&self.cfg);
                if options.len() > 4 && r.w < 540.0 {
                    let mid = options.len().div_ceil(2);
                    for (ri, slice) in [options[..mid].iter(), options[mid..].iter()].into_iter().enumerate() {
                        let sub: Vec<_> = slice.copied().collect();
                        let names = labels(&sub);
                        let chosen = sub.iter().position(|(v, _)| *v == cur);
                        let segs = widgets::segments(p, &self.ptr, r.x + INSET, r.y + 68.0 + ri as f32 * 38.0, &names, chosen);
                        dst.extend(segs.into_iter().zip(sub).map(|(s, (v, _))| (s, Hit::Choice(table, key, v))));
                    }
                } else {
                    let names = labels(options);
                    let chosen = options.iter().position(|(v, _)| *v == cur);
                    let y = if options.len() > 4 { r.y + 72.0 } else { cy };
                    let w = widgets::segments_width(p, &names);
                    let x = if options.len() > 4 { (right - w).max(r.x + INSET) } else { right - w };
                    let segs = widgets::segments(p, &self.ptr, x, y, &names, chosen);
                    dst.extend(segs.into_iter().zip(options.iter()).map(|(s, (v, _))| (s, Hit::Choice(table, key, v))));
                }
            }
            Control::Slider { .. } => self.draw_slider(p, right, cy, i, row, dst),
            Control::DockStyles => super::dock_styles::draw_dock_styles(p, &self.ptr, r, &self.cfg, dst),
            Control::PhoneBridge => draw_phone_bridge(p, &self.ptr, r, &self.cfg, dst),
            Control::WheelOrder => super::wheel_order::draw_wheel_order(p, &self.ptr, r, &self.cfg, dst),
            Control::CustomShortcuts => super::shortcuts::draw_shortcuts(
                p,
                &self.ptr,
                r,
                self.recording_shortcut,
                self.draft_action,
                self.shortcut_err.as_deref(),
                &self.shortcut_query,
                self.shortcut_search_focused,
                dst,
            ),
            Control::SetupGuide => draw_setup_guide(p, &self.ptr, r, dst),
            Control::Themes => self.draw_themes(p, r, dst),
            Control::Muted => {
                let hint = tr("None. Use the bell-off button on a notification to mute its app.");
                self.draw_chips(p, r, &self.cfg.notifications.muted_apps, hint, Hit::Unmute, dst);
            }
            Control::Skipped => {
                let hint = tr("None. Use the button on a clipboard item to skip its app.");
                self.draw_chips(p, r, &self.cfg.clipboard.skip_apps, hint, Hit::Unskip, dst);
            }
            Control::DataFolder => draw_data(p, &self.ptr, r, dst),
            Control::Updates => draw_updates(p, &self.ptr, r, &crate::update::status(), dst),
            Control::Language => self.draw_languages(p, r, dst),
            Control::Calendars => {
                let mut cal = Vec::new();
                calendars::draw(p, &self.ptr, r, self.provider, &mut cal);
                dst.extend(cal.into_iter().map(|(r, h)| (r, Hit::Cal(h))));
            }
            Control::AiAssistants | Control::AiAdd | Control::Player => {
                let mut got = Vec::new();
                match row.control {
                    Control::AiAssistants => apps::draw_assistants(p, &self.ptr, r, &self.cfg, &mut got),
                    Control::AiAdd => apps::draw_add(p, &self.ptr, r, &self.cfg, self.apps_said.map(tr), &mut got),
                    _ => apps::draw_player(p, &self.ptr, r, &self.cfg, &mut got),
                }
                dst.extend(got.into_iter().map(|(r, h)| (r, Hit::Apps(h))));
            }
            Control::Sound(target) => {
                let mut got = Vec::new();
                sounds::draw(p, &self.ptr, r, *target, &self.cfg, &mut got);
                dst.extend(got.into_iter().map(|(r, h)| (r, Hit::Sound(h))));
            }
        }
    }

    fn draw_label(&self, p: &mut Painter, r: RectF, row: &Row, locked: Option<&'static str>) {
        let room = self.control_w(p, row);
        let w = r.w - 2.0 * INSET - if room > 0.0 { room + 16.0 } else { 0.0 };
        let has_desc = !row.desc.is_empty();
        let top = if row.control.is_block() || has_desc || locked.is_some() { r.y + 12.0 } else { r.y + (r.h - 20.0) / 2.0 };
        let label = TextStyle { size: 14.0, color: if locked.is_some() { faint(0x64) } else { WHITE }, ..TextStyle::default() };
        p.text(tr(row.label), RectF { x: r.x + INSET, y: top, w, h: 20.0 }, &label);
        if has_desc {
            let d = TextStyle { size: 12.0, color: faint(if locked.is_some() { 0x58 } else { 0xA8 }), ..TextStyle::default() };
            p.text(tr(row.desc), RectF { x: r.x + INSET, y: top + 21.0, w, h: 18.0 }, &d);
        }
        if let Some(parent) = locked {
            let note = trf("Requires “{}” to be enabled", &[&tr(parent)]);
            let ny = if has_desc { top + 40.0 } else { top + 21.0 };
            p.text(&note, RectF { x: r.x + INSET, y: ny, w, h: 16.0 }, &TextStyle { size: 11.5, color: Rgba(0xFF, 0xB8, 0x4D, 0xD0), ..TextStyle::default() });
        }
    }

    fn draw_slider(&self, p: &mut Painter, right: f32, cy: f32, i: usize, row: &Row, hits: &mut Vec<(RectF, Hit)>) {
        let Control::Slider { min, max, step, unit, get, .. } = &row.control else { return };
        let dragged = matches!(self.drag, Some((di, _, _)) if di == i);
        let v = match self.drag {
            Some((di, _, dv)) if di == i => dv,
            _ => get(&self.cfg),
        };
        let track = RectF { x: right - SLIDER_W, y: cy - 10.0, w: SLIDER_W, h: 20.0 };
        let hit = RectF { x: track.x - 10.0, y: cy - 14.0, w: track.w + 20.0, h: 28.0 };
        let look = if dragged { Look::Pressed } else { self.ptr.look(hit) };
        widgets::slider(p, track, (v - min) / (max - min), look);
        let st = TextStyle { size: 12.0, color: faint(0xC8), align: Align::Right, mono: true, ..TextStyle::default() };
        p.text(&format!("{}{unit}", slider_toml(v, *step)), RectF { x: track.x - VALUE_W, y: cy - 9.0, w: VALUE_W - 16.0, h: 18.0 }, &st);
        hits.push((hit, Hit::Slider(i, track)));
    }

    fn draw_themes(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = super::cards::themes_in_row(r.w);
        for (i, name) in self.cfg.theme_names().into_iter().enumerate() {
            let Some(t) = self.cfg.themes.get(name) else { continue };
            let x = r.x + INSET + (i % in_row) as f32 * (SWATCH_W + SWATCH_GAP);
            let card = RectF { x, y: r.y + 60.0 + (i / in_row) as f32 * SWATCH_STEP, w: SWATCH_W, h: 62.0 };
            let look = self.ptr.look(card);
            let ring = RectF { x: card.x - 3.5, y: card.y - 3.5, w: card.w + 7.0, h: card.h + 7.0 };
            if *name == self.cfg.theme {
                p.round_rect_stroke(ring, R_CARD + 2.0, 2.0, p.theme.accent);
            } else if look != Look::Idle {
                p.round_rect_stroke(ring, R_CARD + 2.0, 1.5, lit(0x40, look));
            }
            let fill = Rgba(t.tint.0, t.tint.1, t.tint.2, t.tint.3.max(0xD0));
            p.round_rect(card, R_CARD - 1.0, fill);
            p.sheen(card, R_CARD - 1.0, WHITE, 0x14);
            p.round_rect_stroke(card, R_CARD - 1.0, 1.0, faint(0x18));
            p.round_rect(RectF { x: card.x + 14.0, y: card.y + 14.0, w: 44.0, h: 10.0 }, 5.0, Rgba(t.text.0, t.text.1, t.text.2, 0xE0));
            p.circle(card.x + card.w - 18.0, card.y + 19.0, 5.0, t.accent);
            let st = TextStyle { size: 12.0, weight: 600, color: t.text, ..TextStyle::default() };
            p.text(&theme_name(name), RectF { x: card.x + 14.0, y: card.y + 34.0, w: card.w - 20.0, h: 18.0 }, &st);
            if look == Look::Pressed {
                p.round_rect(card, R_CARD - 1.0, Rgba(0, 0, 0, 0x30));
            }
            hits.push((card, Hit::Theme(name.to_string())));
        }
    }

    fn draw_languages(&self, p: &mut Painter, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
        let in_row = super::cards::languages_in_row(r.w);
        let w = (r.w - 2.0 * INSET - (in_row - 1) as f32 * LANG_GAP) / in_row as f32;
        let chosen = chosen_language(&self.cfg.general.language);
        for (i, (code, name)) in languages().into_iter().enumerate() {
            let x = r.x + INSET + (i % in_row) as f32 * (w + LANG_GAP);
            let chip = RectF { x, y: r.y + LANG_TOP + (i / in_row) as f32 * LANG_STEP, w, h: LANG_H };
            let system = code == crate::i18n::SYSTEM;
            let sub = system.then(|| crate::i18n::windows_lang().native_name());
            widgets::chip(p, &self.ptr, chip, if system { tr(name) } else { name }, sub, code == chosen);
            hits.push((chip, Hit::Language(code)));
        }
    }

    fn draw_chips(&self, p: &mut Painter, r: RectF, list: &[String], hint: &str, off: fn(String) -> Hit, hits: &mut Vec<(RectF, Hit)>) {
        let y = r.y + 58.0;
        if list.is_empty() {
            let st = TextStyle { size: 12.0, color: faint(0x80), ..TextStyle::default() };
            p.text(hint, RectF { x: r.x + INSET, y, w: r.w - 2.0 * INSET, h: 20.0 }, &st);
            return;
        }
        let st = TextStyle { size: 12.0, color: WHITE, ..TextStyle::default() };
        let mut x = r.x + INSET;
        for app in list {
            let w = p.text_width(app, &st).ceil() + 40.0;
            let chip = RectF { x, y, w, h: 28.0 };
            p.round_rect(chip, R_CONTROL, faint(0x14));
            p.round_rect_stroke(chip, R_CONTROL, 1.0, faint(0x14));
            p.text(app, RectF { x: chip.x + 12.0, w: chip.w - 34.0, ..chip }, &st);
            let x_btn = RectF { x: chip.x + chip.w - 26.0, w: 24.0, ..chip };
            widgets::cross(p, &self.ptr, x_btn, 9.0);
            hits.push((x_btn, off(app.clone())));
            x += w + 8.0;
        }
    }
}
