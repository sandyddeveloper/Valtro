//! Rendering helpers and card-strip geometry for `WallPanel`.

use super::Pick;
use super::panel::{WallAction, WallPanel};
use super::sources::{SECTIONS, Section};
use super::state::cards;
use crate::config::{Rgba, Theme, WallpaperQuality};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 28.0;
const BAR_H: f32 = 26.0;
const BAR_GAP: f32 = 4.0;
pub(super) const GAP: f32 = 8.0;
const ROWS: usize = 2;
const RADIUS: f32 = 12.0;
/// The ring around the one on the desktop.
const RING: f32 = 2.5;
const WHEEL_STEP: f32 = 90.0;
const SWITCH: (f32, f32) = (30.0, 17.0);
/// The chips: height, space beside their words, and between them.
const CHIP_H: f32 = 22.0;
const CHIP_PAD: f32 = 8.0;
/// On a narrow island; the names get smaller only after that.
const CHIP_PAD_MIN: f32 = 2.5;
const CHIP_TEXT: f32 = 11.5;
const CHIP_GAP: f32 = 2.0;

const GLYPH_CHECK: char = '\u{E73E}';
const GLYPH_EMPTY: char = '\u{E91B}';
const EMPTY: Rgba = Rgba(0x22, 0x22, 0x26, 0xFF);
const SHADE: Rgba = Rgba(0x00, 0x00, 0x00, 0x8C);
const TROUBLE: Rgba = Rgba(0x14, 0x14, 0x16, 0xEE);
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);

pub(super) fn wheel_step() -> f32 {
    WHEEL_STEP
}

/// The chips' padding and text size, so that `n` of them with `text` of names
/// in all (at `CHIP_TEXT`) fit into `room`.
fn chip_fit(text: f32, n: usize, room: f32) -> (f32, f32) {
    let n = n as f32;
    let free = room - n * CHIP_GAP;
    let pad = ((free - text) / (2.0 * n)).clamp(CHIP_PAD_MIN, CHIP_PAD);
    (pad, CHIP_TEXT * ((free - 2.0 * n * pad) / text).clamp(0.5, 1.0))
}

/// Where card `i` goes: down a column, then on to the next.
pub(super) fn card_rect(i: usize, area: RectF, scroll: f32) -> RectF {
    let h = (area.h - GAP * (ROWS - 1) as f32) / ROWS as f32;
    let w = (h * 16.0 / 9.0).round();
    let (col, row) = ((i / ROWS) as f32, (i % ROWS) as f32);
    RectF { x: area.x + col * (w + GAP) - scroll, y: area.y + row * (h + GAP), w, h }
}

pub(super) fn max_scroll(n: usize, area: RectF) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let last = card_rect(n - 1, area, 0.0);
    (last.x + last.w - area.x - area.w).max(0.0)
}

/// The part of `r` inside `view`.
pub(super) fn visible(r: RectF, view: RectF) -> Option<RectF> {
    let (x, right) = (r.x.max(view.x), (r.x + r.w).min(view.x + view.w));
    (right - x > 1.0).then_some(RectF { x, w: right - x, ..r })
}

impl WallPanel {
    pub(super) fn draw_panel(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        self.draw_head(p, RectF { h: HEAD_H, y: area.y - 4.0, ..area }, &theme, hits);
        let bar_y = area.y + HEAD_H - 2.0;
        self.draw_topic_bar(p, RectF { y: bar_y, h: BAR_H, ..area }, &theme, hits);
        let top = HEAD_H + BAR_H + BAR_GAP;
        let strip = RectF { y: area.y + top, h: (area.h - top).max(0.0), ..area };
        if self.shelf().pictures.is_empty() {
            self.draw_empty(p, strip, &theme, hits);
            if let Some(t) = &self.trouble {
                self.draw_trouble(p, strip, t);
            }
            return;
        }
        let cards = cards(&self.shelf().pictures);
        let max = max_scroll(cards.len(), strip);
        let scroll = self.shelf().clamp_scroll(max);
        crate::ui::scroll::report(strip, scroll, strip.w + max, true, WHEEL_STEP);
        p.push_clip(strip);
        for (i, pick) in cards.iter().enumerate() {
            let r = card_rect(i, strip, scroll);
            if let Some(seen) = visible(r, strip) {
                let res = self.res_of(pick);
                self.draw_card(p, r, pick, res, i == 0, &theme);
                hits.push(HitRegion { rect: seen, action: Action::Wall(WallAction::Choose(pick.clone())), drag: false });
                let lk = RectF { x: r.x + 6.0, y: r.y + 6.0, w: 20.0, h: 18.0 };
                if let Some(lk_seen) = visible(lk, strip) {
                    p.round_rect(lk, 6.0, SHADE);
                    p.icon('\u{E72E}', lk, 9.5, WHITE);
                    hits.push(HitRegion { rect: lk_seen, action: Action::Wall(WallAction::SetLock(pick.clone())), drag: false });
                }
            }
        }
        p.pop_clip();
        if let Some(t) = &self.trouble {
            self.draw_trouble(p, strip, t);
        }
    }

    fn res_of(&self, pick: &Pick) -> (u32, u32) {
        let Pick::Picture(id) = pick else { return (0, 0) };
        self.shelves.get(&self.section).and_then(|s| s.pictures.iter().find(|p| &p.id == id)).map_or((0, 0), |p| p.res)
    }

    /// Topic search box + 8K quality pill + Find button below the category chips.
    fn draw_topic_bar(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let q_label = match self.quality {
            WallpaperQuality::Best8K => "8K",
            WallpaperQuality::Native => "HD",
        };
        let btn_st = TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        let find_s = tr("Find");
        let find_w = (p.text_width(find_s, &btn_st).ceil() + 20.0).max(48.0);
        let q_w = 34.0;
        let has_text = !self.field.text.trim().is_empty();
        let clr_w = if has_text { 22.0 } else { 0.0 };
        let clr_gap = if has_text { 4.0 } else { 0.0 };
        let right_w = find_w + q_w + 10.0 + clr_w + clr_gap;
        let bar = RectF { w: (r.w - right_w).max(90.0), ..r };
        self.field.draw_bar(p, bar, tr("Type a topic (e.g. avengers)…"), Some('\u{E721}'));
        hits.push(HitRegion { rect: bar, action: Action::Wall(WallAction::FocusKeyword), drag: false });

        let mut x = bar.x + bar.w + 5.0;
        if has_text {
            let clr = RectF { x, y: r.y + 2.0, w: clr_w, h: r.h - 4.0 };
            p.round_rect(clr, 7.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
            p.icon('\u{E711}', clr, 9.5, theme.subtext);
            hits.push(HitRegion { rect: clr, action: Action::Wall(WallAction::ClearKeyword), drag: false });
            x += clr_w + 4.0;
        }
        let find = RectF { x, y: r.y + 2.0, w: find_w, h: r.h - 4.0 };
        p.round_rect(find, 7.0, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x45));
        p.text(find_s, find, &btn_st);
        hits.push(HitRegion { rect: find, action: Action::Wall(WallAction::ApplyKeyword), drag: false });

        let q = RectF { x: find.x + find.w + 5.0, y: r.y + 2.0, w: q_w, h: r.h - 4.0 };
        let best = self.quality == WallpaperQuality::Best8K;
        let q_bg = if best { Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x2E) } else { Rgba(theme.text.0, theme.text.1, theme.text.2, 0x14) };
        p.round_rect(q, 7.0, q_bg);
        p.text(q_label, q, &TextStyle { color: if best { theme.accent } else { theme.subtext }, ..btn_st });
        hits.push(HitRegion { rect: q, action: Action::Wall(WallAction::ToggleQuality), drag: false });
    }

    /// The chips on the left, the section's switch on the right.
    pub(super) fn draw_head(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let (sw, sh) = SWITCH;
        let on = self.daily == Some(self.section);
        let track = RectF { x: r.x + r.w - sw, y: r.y + (r.h - sh) / 2.0, w: sw, h: sh };
        let off = Rgba(theme.text.0, theme.text.1, theme.text.2, 0x40);
        p.round_rect(track, sh / 2.0, if on { theme.accent } else { off });
        let knob = if on { track.x + sw - sh / 2.0 } else { track.x + sh / 2.0 };
        p.circle(knob, track.y + sh / 2.0, sh / 2.0 - 3.0, WHITE);
        let label = TextStyle { size: 11.5, weight: 600, color: if on { theme.text } else { theme.subtext }, align: Align::Right, ..TextStyle::default() };
        let daily = tr("Daily");
        let dw = p.text_width(daily, &label).ceil().max(36.0);
        let words = RectF { x: track.x - dw - 6.0, w: dw, ..r };
        p.text(daily, words, &label);
        let both = RectF { x: words.x, w: r.x + r.w - words.x, ..r };
        hits.push(HitRegion { rect: both, action: Action::Wall(WallAction::ToggleDaily), drag: false });

        let st = TextStyle { size: CHIP_TEXT, weight: 600, align: Align::Center, ..TextStyle::default() };
        // A little more than measured: each width is rounded up below.
        let names: f32 = SECTIONS.iter().map(|(_, _, name)| p.text_width(tr(name), &st) + 1.0).sum();
        let (pad, size) = chip_fit(names, SECTIONS.len(), words.x - r.x);
        let st = TextStyle { size, ..st };
        let mut x = r.x;
        for (section, _, name) in SECTIONS {
            let name = tr(name);
            let w = p.text_width(name, &st).ceil() + 2.0 * pad;
            let chip = RectF { x, y: r.y + (r.h - CHIP_H) / 2.0, w, h: CHIP_H };
            let here = section == self.section;
            p.light_as(chip, CHIP_H / 2.0);
            if here {
                p.round_rect(chip, CHIP_H / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x28));
            }
            p.text(name, chip, &TextStyle { color: if here { theme.text } else { theme.subtext }, ..st });
            if self.daily == Some(section) {
                p.circle(chip.x + chip.w - 4.0, chip.y + 5.0, 2.0, theme.accent);
            }
            hits.push(HitRegion { rect: RectF { w: w + CHIP_GAP, y: r.y, h: r.h, ..chip }, action: Action::Wall(WallAction::Section(section)), drag: false });
            x += w + CHIP_GAP;
        }
    }

    /// What went wrong, over the cards' lower edge.
    fn draw_trouble(&self, p: &mut Painter, r: RectF, words: &str) {
        // Made in English on a worker thread: shown in the current language.
        let words = tr(words);
        let st = TextStyle { size: 12.0, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
        let w = (p.text_width(words, &st).ceil() + 28.0).min(r.w);
        let pill = RectF { x: r.x + (r.w - w) / 2.0, y: r.y + r.h - 34.0, w, h: 26.0 };
        p.round_rect(pill, 13.0, TROUBLE);
        p.text(words, pill, &st);
    }

    fn draw_card(&self, p: &mut Painter, r: RectF, pick: &Pick, res: (u32, u32), todays: bool, theme: &Theme) {
        let on = self.current.as_ref() == Some(pick);
        let inner = if on {
            p.round_rect(r, RADIUS, theme.accent);
            r.inset(RING)
        } else {
            r
        };
        let radius = if on { RADIUS - RING } else { RADIUS };
        match self.thumbs.get(pick) {
            Some(b) => p.image(b, inner, radius),
            None => {
                if on {
                    // Or the ring's colour would fill the card.
                    p.round_rect(inner, radius, EMPTY);
                }
                p.round_rect(inner, radius, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x18));
                p.icon(GLYPH_EMPTY, inner, 16.0, theme.subtext);
            }
        }
        let name = match pick {
            Pick::Yours => Some(tr("Yours")),
            Pick::Picture(_) if todays => Some(tr("Today's")),
            Pick::Picture(_) => None,
        };
        let small = TextStyle { size: 10.5, weight: 600, color: WHITE, align: Align::Center, ..TextStyle::default() };
        if let Some(name) = name {
            let w = p.text_width(name, &small).ceil() + 14.0;
            let tag = RectF { x: r.x + 7.0, y: r.y + r.h - 25.0, w, h: 18.0 };
            p.round_rect(tag, 9.0, SHADE);
            p.text(name, tag, &small);
        }
        if let Some(badge) = super::keyword::res_badge(res) {
            let bw = p.text_width(badge, &small).ceil() + 10.0;
            let br = RectF { x: r.x + r.w - bw - 7.0, y: r.y + r.h - 25.0, w: bw, h: 18.0 };
            p.round_rect(br, 9.0, SHADE);
            p.text(badge, br, &small);
        }
        if on {
            let c = RectF { x: r.x + r.w - 25.0, y: r.y + 7.0, w: 18.0, h: 18.0 };
            p.round_rect(c, 9.0, SHADE);
            p.icon(GLYPH_CHECK, c, 9.5, WHITE);
        }
        if self.changes.marked() == Some(pick) {
            p.round_rect(r, RADIUS, SHADE);
            p.text(tr("Changing…"), r, &TextStyle { size: 12.0, ..small });
        }
    }

    /// Nothing to show yet or the user's own wallpaper only.
    fn draw_empty(&self, p: &mut Painter, r: RectF, theme: &Theme, hits: &mut Vec<HitRegion>) {
        let mid = r.y + r.h / 2.0;
        let st = TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        if self.section == Section::Keyword && super::keyword::clean_keyword(&self.keyword).is_empty() {
            p.text(tr("Type a topic above (e.g. avengers) for 8K wallpapers"), RectF { y: mid - 10.0, h: 20.0, ..r }, &st);
            return;
        }
        if self.shelves.get(&self.section).is_none_or(|s| s.looking) {
            p.text(tr("Getting today's pictures…"), RectF { y: mid - 10.0, h: 20.0, ..r }, &st);
            return;
        }
        let label = tr("Try again");
        let bst = TextStyle { weight: 600, color: theme.text, ..st };
        let bw = (p.text_width(label, &bst).ceil() + 28.0).max(100.0);
        let b = RectF { x: r.x + r.w / 2.0 - bw / 2.0, y: mid - 15.0, w: bw, h: 30.0 };
        p.round_rect(b, 15.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x24));
        p.text(label, b, &bst);
        hits.push(HitRegion { rect: b, action: Action::Wall(WallAction::Retry), drag: false });
    }
}
