//! Direct2D renderer for the First-Run guided profile picker:
//! "Everyday, Developer, or Gamer?" (zero emojis, Fluent glyphs only).

use crate::config::{PANELS, Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::PanelId;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const MODAL_W: f32 = 620.0;
pub const MODAL_H: f32 = 472.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UserProfile {
    Everyday,
    Developer,
    Gamer,
}

impl UserProfile {
    pub const ALL: [UserProfile; 3] = [Self::Everyday, Self::Developer, Self::Gamer];

    pub fn glyph(self) -> char {
        match self {
            Self::Everyday => '\u{E80F}',
            Self::Developer => '\u{E943}',
            Self::Gamer => '\u{E7FC}',
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Everyday => k!("Everyday"),
            Self::Developer => k!("Developer"),
            Self::Gamer => k!("Gamer"),
        }
    }

    pub fn desc(self) -> &'static str {
        match self {
            Self::Everyday => k!("Clean clock, weather, calendar, todo, notes, eye care and battery alerts"),
            Self::Developer => k!("Dev Hub pinned, 24-hour clock, clipboard history and system vitals"),
            Self::Gamer => k!("FPS & heat HUD on pill, hide in fullscreen, focus glow and quiet popups"),
        }
    }

    pub fn accent(self) -> Rgba {
        match self {
            Self::Everyday => Rgba(0x38, 0xBD, 0xF8, 0xFF),
            Self::Developer => Rgba(0x34, 0xD3, 0x99, 0xFF),
            Self::Gamer => Rgba(0xA7, 0x8B, 0xFA, 0xFF),
        }
    }

    pub fn default_tabs(self) -> &'static [&'static str] {
        match self {
            Self::Everyday => &["music", "search", "calendar", "todo", "widgets", "controls"],
            Self::Developer => &["search", "clipboard", "notes", "todo", "widgets", "tools"],
            Self::Gamer => &["music", "vitals", "controls", "notifications", "widgets"],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TourBtn {
    Pick(UserProfile),
    ToggleTab(usize),
    SelectAll,
    Apply,
    Skip,
}

fn alpha(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

pub fn draw_first_run(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    selected: UserProfile,
    tabs: &[String],
    hits: &mut Vec<(RectF, TourBtn)>,
) {
    let rad = 22.0;
    let fill = Rgba(theme.tint.0, theme.tint.1, theme.tint.2, theme.tint.3.max(0xE8));
    p.round_rect(full, rad, fill);
    p.sheen(full, rad, Rgba(0xFF, 0xFF, 0xFF, 0xFF), 0x10);
    p.round_rect_stroke(full, rad, 1.2, alpha(theme.text, 0x30));

    crate::ui::valtro::draw_badge(p, RectF { x: 24.0, y: 20.0, w: 34.0, h: 34.0 });
    p.text(tr("Welcome to Valtro"), RectF { x: 68.0, y: 18.0, w: full.w - 140.0, h: 24.0 }, &TextStyle { size: 19.0, weight: 700, color: theme.text, ..TextStyle::default() });
    p.text(tr("Pick a starting layout — you can change any setting later"), RectF { x: 68.0, y: 42.0, w: full.w - 120.0, h: 18.0 }, &TextStyle { size: 12.5, color: theme.subtext, ..TextStyle::default() });

    let gap = 12.0;
    let card_w = (full.w - 48.0 - gap * 2.0) / 3.0;
    let (card_y, card_h) = (72.0, 152.0);
    for (i, prof) in UserProfile::ALL.into_iter().enumerate() {
        let r = RectF { x: 24.0 + i as f32 * (card_w + gap), y: card_y, w: card_w, h: card_h };
        let (on, ac) = (prof == selected, prof.accent());
        p.round_rect(r, 14.0, if on { alpha(ac, 0x26) } else { alpha(theme.text, 0x0E) });
        p.round_rect_stroke(r, 14.0, if on { 2.0 } else { 1.0 }, if on { ac } else { alpha(theme.text, 0x1E) });
        let icon_r = RectF { x: r.x + r.w * 0.5 - 18.0, y: r.y + 14.0, w: 36.0, h: 36.0 };
        p.round_rect(icon_r, 11.0, alpha(ac, if on { 0x38 } else { 0x1E }));
        p.icon(prof.glyph(), icon_r, 18.0, ac);
        p.text(tr(prof.title()), RectF { x: r.x + 8.0, y: r.y + 56.0, w: r.w - 16.0, h: 20.0 }, &TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() });
        let d_st = TextStyle { size: 11.0, color: if on { theme.text } else { theme.subtext }, align: Align::Center, ellipsis: false, ..TextStyle::default() };
        if let Some(layout) = p.lines(tr(prof.desc()), r.w - 20.0, &d_st) { p.draw_lines(&layout, r.x + 10.0, r.y + 80.0, d_st.color); }
        p.text(&format!("{}", i + 1), RectF { x: r.x + r.w - 22.0, y: r.y + 8.0, w: 16.0, h: 16.0 }, &TextStyle { size: 11.0, weight: 700, color: alpha(theme.subtext, 0xAA), align: Align::Center, mono: true, ..TextStyle::default() });
        hits.push((r, TourBtn::Pick(prof)));
    }

    let ac = selected.accent();
    let hdr_y = 236.0;
    p.text(&trf("Island tabs ({} selected)", &[&tabs.len()]), RectF { x: 24.0, y: hdr_y, w: 340.0, h: 20.0 }, &TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() });
    let all_on = tabs.len() == PANELS.len();
    let all_r = RectF { x: full.w - 114.0, y: hdr_y - 2.0, w: 90.0, h: 22.0 };
    p.round_rect(all_r, 8.0, alpha(ac, if all_on { 0x30 } else { 0x16 }));
    p.text(if all_on { tr("Preset") } else { tr("Select All") }, all_r, &TextStyle { size: 11.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push((all_r, TourBtn::SelectAll));

    let (cols, cw, ch, gx, gy) = (4usize, (full.w - 48.0 - 18.0) / 4.0, 26.0, 6.0, 6.0);
    for (idx, name) in PANELS.iter().enumerate() {
        let Some(id) = PanelId::from_config_name(name) else { continue };
        let (col, row) = (idx % cols, idx / cols);
        let r = RectF { x: 24.0 + col as f32 * (cw + gx), y: 264.0 + row as f32 * (ch + gy), w: cw, h: ch };
        let checked = tabs.iter().any(|t| t == name);
        p.round_rect(r, 8.0, if checked { alpha(ac, 0x20) } else { alpha(theme.text, 0x0C) });
        p.round_rect_stroke(r, 8.0, 1.0, if checked { alpha(ac, 0x80) } else { alpha(theme.text, 0x18) });
        p.icon(if checked { '\u{E73A}' } else { '\u{E739}' }, RectF { x: r.x + 6.0, y: r.y, w: 14.0, h: r.h }, 11.5, if checked { ac } else { theme.subtext });
        p.text(tr(id.title()), RectF { x: r.x + 24.0, y: r.y, w: r.w - 28.0, h: r.h }, &TextStyle { size: 11.0, weight: if checked { 600 } else { 400 }, color: if checked { theme.text } else { theme.subtext }, ellipsis: true, ..TextStyle::default() });
        hits.push((r, TourBtn::ToggleTab(idx)));
    }

    let skip_r = RectF { x: full.w - 260.0, y: full.h - 50.0, w: 92.0, h: 34.0 };
    p.round_rect(skip_r, 11.0, alpha(theme.text, 0x14));
    p.text(tr("Skip"), skip_r, &TextStyle { size: 13.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
    hits.push((skip_r, TourBtn::Skip));

    let ok_r = RectF { x: full.w - 158.0, y: full.h - 50.0, w: 134.0, h: 34.0 };
    p.round_rect(ok_r, 11.0, ac);
    p.text(tr("Apply & Start"), ok_r, &TextStyle { size: 13.0, weight: 700, color: Rgba(0x0A, 0x0D, 0x12, 0xFF), align: Align::Center, ..TextStyle::default() });
    hits.push((ok_r, TourBtn::Apply));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    #[test]
    fn first_run_profile_picker_renders_cleanly() {
        let theme = Theme::default();
        let mut hits = Vec::new();
        let tabs: Vec<String> = UserProfile::Developer.default_tabs().iter().map(|s| (*s).into()).collect();
        shot::clear("first_run_tour", MODAL_W as u32, MODAL_H as u32, |p| {
            draw_first_run(p, RectF { x: 0.0, y: 0.0, w: MODAL_W, h: MODAL_H }, &theme, UserProfile::Developer, &tabs, &mut hits);
        });
        assert!(hits.iter().any(|(_, b)| *b == TourBtn::SelectAll));
        assert_eq!(hits.iter().filter(|(_, b)| matches!(b, TourBtn::ToggleTab(_))).count(), PANELS.len());
        assert!(hits.iter().any(|(_, b)| *b == TourBtn::Apply));
        assert!(hits.iter().any(|(_, b)| *b == TourBtn::Skip));
        assert_eq!(hits.iter().filter(|(_, b)| matches!(b, TourBtn::Pick(_))).count(), 3);
    }
}
