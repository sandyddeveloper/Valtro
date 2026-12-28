//! Direct2D glass renderer for the centered "What's New" Release Catalog modal.
//! Uses Segoe MDL2 / Fluent icons only (zero emojis).

use super::changelog::{ChangeItem, ChangeKind, ReleaseEntry};
use crate::config::{Backdrop, BarStyleSpec, Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::render::GlassPolicy;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const MODAL_W: f32 = 640.0;
pub const MODAL_H: f32 = 468.0;

const IMPROVED_TEAL: Rgba = Rgba(0x2D, 0xD4, 0xBF, 0xFF);
const FIXED_GOLD: Rgba = Rgba(0xF5, 0x9E, 0x0B, 0xFF);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Kind(ChangeKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhatsNewAction {
    Close,
    SetFilter(Filter),
    PickVersion(usize),
    OpenTarget(String),
    OpenGitHub,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub rect: RectF,
    pub action: WhatsNewAction,
}

pub struct DrawOut {
    pub hits: Vec<Hit>,
    pub list_rect: RectF,
    pub content_h: f32,
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn kind_color(kind: ChangeKind, accent: Rgba) -> Rgba {
    match kind {
        ChangeKind::New => accent,
        ChangeKind::Improved => IMPROVED_TEAL,
        ChangeKind::Fixed => FIXED_GOLD,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_modal(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    spec: BarStyleSpec,
    rad: f32,
    releases: &[ReleaseEntry],
    selected: usize,
    upgraded_from: Option<&str>,
    filter: Filter,
    scroll: f32,
) -> DrawOut {
    let mut hits = Vec::new();
    let dark = theme.text.0 > 128;
    let win11 = GlassPolicy::host_backdrop_supported();
    let fill = if win11 && theme.backdrop != Backdrop::Solid {
        Rgba(theme.tint.0, theme.tint.1, theme.tint.2, theme.tint.3.max(0xD2))
    } else {
        Rgba(0x16, 0x16, 0x1A, 0xF0)
    };
    if cfg!(test) || !win11 || theme.backdrop == Backdrop::Solid {
        p.round_rect(full, rad, fill);
    }
    p.sheen(full, rad, if dark { Rgba(0xFF, 0xFF, 0xFF, 0xFF) } else { theme.text }, spec.sheen_alpha.max(20));
    p.round_rect_stroke(full, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha.max(if dark { 0x26 } else { 0x55 })));

    let entry = releases.get(selected).or_else(|| releases.first());
    let ver = entry.map_or(env!("CARGO_PKG_VERSION"), |e| e.version.as_str());

    // Header strip.
    let head = RectF { x: full.x + 20.0, y: full.y + 16.0, w: full.w - 40.0, h: 28.0 };
    p.icon('\u{E734}', RectF { w: 22.0, ..head }, 17.0, theme.accent);
    let title = trf("What's New in v{}", &[&ver]);
    let title_st = TextStyle { size: 17.0, weight: 700, color: theme.text, ..TextStyle::default() };
    let tw = p.text_width(&title, &title_st).ceil() + 4.0;
    p.text(&title, RectF { x: head.x + 28.0, w: tw.min(head.w - 140.0), ..head }, &title_st);

    if let Some(from) = upgraded_from.filter(|f| !f.is_empty() && *f != ver) {
        let btxt = trf("from v{}", &[&from]);
        let bst = TextStyle { size: 10.5, weight: 600, color: theme.accent, align: Align::Center, ..TextStyle::default() };
        let bw = (p.text_width(&btxt, &bst).ceil() + 18.0).min(110.0);
        let br = RectF { x: head.x + 34.0 + tw.min(head.w - 140.0), y: head.y + 5.0, w: bw, h: 20.0 };
        p.round_rect(br, 10.0, faint(theme.accent, 0x2A));
        p.text(&btxt, br, &bst);
    }

    let cls = RectF { x: head.x + head.w - 30.0, y: head.y, w: 30.0, h: 30.0 };
    p.round_rect(cls, 15.0, faint(theme.text, 0x16));
    p.icon('\u{E711}', cls, 11.5, theme.text);
    hits.push(Hit { rect: cls, action: WhatsNewAction::Close });

    let sub = entry.map(|e| if e.date.is_empty() { e.headline.clone() } else { format!("{} · {}", e.headline, e.date) }).unwrap_or_default();
    p.text(&sub, RectF { x: head.x + 28.0, y: head.y + 28.0, w: head.w - 64.0, h: 18.0 }, &TextStyle { size: 12.0, color: theme.subtext, ellipsis: true, ..TextStyle::default() });

    // Category filter chips.
    let items: &[ChangeItem] = entry.map_or(&[], |e| e.items.as_slice());
    let cnt = |k: ChangeKind| items.iter().filter(|i| i.kind == k).count();
    let chip_y = head.y + 56.0;
    let mut cx = head.x;
    for (f, lbl, col) in [
        (Filter::All, trf("All · {}", &[&items.len()]), theme.accent),
        (Filter::Kind(ChangeKind::New), trf("New · {}", &[&cnt(ChangeKind::New)]), theme.accent),
        (Filter::Kind(ChangeKind::Improved), trf("Improved · {}", &[&cnt(ChangeKind::Improved)]), IMPROVED_TEAL),
        (Filter::Kind(ChangeKind::Fixed), trf("Fixed · {}", &[&cnt(ChangeKind::Fixed)]), FIXED_GOLD),
    ] {
        let on = filter == f;
        let st = TextStyle { size: 11.5, weight: if on { 700 } else { 600 }, color: if on { theme.text } else { theme.subtext }, align: Align::Center, ..TextStyle::default() };
        let cw = (p.text_width(&lbl, &st).ceil() + 24.0).max(66.0);
        let cr = RectF { x: cx, y: chip_y, w: cw, h: 26.0 };
        p.round_rect(cr, 13.0, faint(if on { col } else { theme.text }, if on { 0x36 } else { 0x12 }));
        if on { p.round_rect_stroke(cr, 13.0, 1.0, faint(col, 0x88)); }
        p.text(&lbl, cr, &st);
        hits.push(Hit { rect: cr, action: WhatsNewAction::SetFilter(f) });
        cx += cw + 8.0;
    }

    // Scrollable catalog cards.
    let list_r = RectF { x: head.x, y: chip_y + 38.0, w: head.w, h: full.h - (chip_y + 38.0) - 58.0 };
    let shown: Vec<&ChangeItem> = items.iter().filter(|i| match filter { Filter::All => true, Filter::Kind(k) => i.kind == k }).collect();
    let card_h = 74.0;
    let gap = 8.0;
    let content_h = (shown.len() as f32 * (card_h + gap) - gap).max(0.0);

    p.push_clip(list_r);
    if shown.is_empty() {
        p.text(tr("Nothing in this category"), RectF { h: 32.0, ..list_r }, &TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    } else {
        for (idx, it) in shown.iter().enumerate() {
            let cy = list_r.y + idx as f32 * (card_h + gap) - scroll;
            if cy + card_h <= list_r.y || cy >= list_r.y + list_r.h { continue; }
            let cr = RectF { x: list_r.x, y: cy, w: list_r.w, h: card_h };
            let col = kind_color(it.kind, theme.accent);
            p.round_rect(cr, 14.0, faint(theme.text, 0x12));
            p.round_rect(RectF { x: cr.x + 8.0, y: cr.y + 12.0, w: 3.5, h: cr.h - 24.0 }, 1.8, col);
            let badge = RectF { x: cr.x + 20.0, y: cr.y + 13.0, w: 22.0, h: 22.0 };
            p.round_rect(badge, 7.0, faint(col, 0x26));
            p.icon(it.kind.glyph(), badge, 11.5, col);

            let has_open = !it.target.is_empty();
            let text_w = cr.w - if has_open { 138.0 } else { 62.0 };
            p.text(&it.title, RectF { x: cr.x + 50.0, y: cr.y + 12.0, w: text_w, h: 20.0 }, &TextStyle { size: 13.5, weight: 700, color: theme.text, ellipsis: true, ..TextStyle::default() });
            if !it.detail.is_empty() {
                let d_st = TextStyle { size: 11.5, color: faint(theme.text, 0xC8), ..TextStyle::default() };
                if let Some(layout) = p.lines(&it.detail, text_w, &d_st) {
                    p.draw_lines(&layout, cr.x + 50.0, cr.y + 34.0, d_st.color);
                }
            }
            if has_open {
                let br = RectF { x: cr.x + cr.w - 78.0, y: cr.y + 24.0, w: 66.0, h: 26.0 };
                p.round_rect(br, 13.0, faint(col, 0x2C));
                p.round_rect_stroke(br, 13.0, 1.0, faint(col, 0x66));
                p.text(tr("Open"), br, &TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
                let t = br.y.max(list_r.y);
                let b = (br.y + br.h).min(list_r.y + list_r.h);
                if b > t {
                    hits.push(Hit { rect: RectF { y: t, h: b - t, ..br }, action: WhatsNewAction::OpenTarget(it.target.clone()) });
                }
            }
        }
    }
    p.pop_clip();

    // Footer: version chips + GitHub link + primary Got it button.
    let fy = full.y + full.h - 46.0;
    let mut vx = head.x;
    for (i, rel) in releases.iter().take(4).enumerate() {
        let on = i == selected;
        let lbl = format!("v{}", rel.version);
        let st = TextStyle { size: 11.0, weight: if on { 700 } else { 500 }, color: if on { theme.text } else { theme.subtext }, align: Align::Center, ..TextStyle::default() };
        let vw = 54.0;
        let vr = RectF { x: vx, y: fy + 2.0, w: vw, h: 26.0 };
        p.round_rect(vr, 13.0, faint(if on { theme.accent } else { theme.text }, if on { 0x30 } else { 0x10 }));
        p.text(&lbl, vr, &st);
        hits.push(Hit { rect: vr, action: WhatsNewAction::PickVersion(i) });
        vx += vw + 6.0;
    }

    let got_r = RectF { x: head.x + head.w - 98.0, y: fy, w: 98.0, h: 30.0 };
    p.round_rect(got_r, 15.0, theme.accent);
    let ink = if (0.299 * f32::from(theme.accent.0) + 0.587 * f32::from(theme.accent.1) + 0.114 * f32::from(theme.accent.2)) > 145.0 { Rgba(0x10, 0x10, 0x12, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) };
    p.text(tr("Got it"), got_r, &TextStyle { size: 12.5, weight: 700, color: ink, align: Align::Center, ..TextStyle::default() });
    hits.push(Hit { rect: got_r, action: WhatsNewAction::Close });

    let gh_r = RectF { x: got_r.x - 134.0, y: fy, w: 124.0, h: 30.0 };
    p.round_rect(gh_r, 15.0, faint(theme.text, 0x14));
    p.text(tr("Full release notes"), gh_r, &TextStyle { size: 11.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    hits.push(Hit { rect: gh_r, action: WhatsNewAction::OpenGitHub });

    DrawOut { hits, list_rect: list_r, content_h }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::update::changelog::load_embedded;

    #[test]
    fn whats_new_modal_renders_cleanly_for_win10_and_win11() {
        let cfg = Config::default();
        let theme = Theme::default();
        let spec = cfg.taskbar.style.spec();
        let releases = load_embedded();
        crate::ui::painter::shot::take("whats_new_catalog", MODAL_W as u32, MODAL_H as u32, |p| {
            let out = draw_modal(p, RectF { x: 0.0, y: 0.0, w: MODAL_W, h: MODAL_H }, &theme, spec, 20.0, &releases, 0, Some("1.3.5"), Filter::All, 0.0);
            assert!(out.hits.len() >= 6);
            assert!(out.content_h > 0.0);
        });
    }
}
