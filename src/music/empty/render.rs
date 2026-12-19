//! Vinyl record, tonearm, and launch-pill rendering for the empty Music tab.

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use super::{Last, Place};
use crate::config::Rgba;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::ui::brand::Brands;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Painter, TextStyle};

const DISC_R: f32 = 73.0;
const LABEL_R: f32 = 27.0;
const HOLE_R: f32 = 3.5;
/// Grooves, as parts of the record's radius.
const GROOVES: [f32; 6] = [0.46, 0.55, 0.64, 0.73, 0.83, 0.93];
const VINYL: Rgba = Rgba(0x10, 0x10, 0x13, 0xF2);
/// From the record's middle to the arm beside it.
const ARM_X: f32 = DISC_R + 17.0;
const TEXT_GAP: f32 = 22.0;

pub(super) const PILL_H: f32 = 32.0;
pub(super) const PILL_PAD: f32 = 11.0;
pub(super) const PILL_ICON: f32 = 16.0;
const PILL_GAP: f32 = 8.0;
const PILL_ALPHA: u8 = 0x1C;
const GLYPH_APP: char = '\u{E8D6}';

fn at(cx: f32, cy: f32, r: f32, turn: f32) -> Vector2 {
    let a = turn * std::f32::consts::TAU;
    Vector2 { x: cx + r * a.cos(), y: cy + r * a.sin() }
}

fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Vec<Vector2> {
    const STEPS: usize = 72;
    (0..=STEPS).map(|i| at(cx, cy, r, from + (to - from) * i as f32 / STEPS as f32)).collect()
}

/// A record, its label the last track's picture.
fn draw_record(p: &mut Painter, cx: f32, cy: f32, art: Option<&ID2D1Bitmap1>) {
    let theme = p.theme.clone();
    let light = |a: u8| Rgba(theme.text.0, theme.text.1, theme.text.2, a);
    p.circle(cx, cy, DISC_R, VINYL);
    // Light falling across it, from two sides.
    for (from, to, a) in [(0.60, 0.70, 0x10), (0.62, 0.68, 0x10), (0.10, 0.20, 0x0C), (0.12, 0.18, 0x0C)] {
        let mut wedge = arc(cx, cy, DISC_R - 1.0, from, to);
        wedge.push(Vector2 { x: cx, y: cy });
        p.fill_polygon(&wedge, light(a));
    }
    for g in GROOVES {
        p.stroke(&arc(cx, cy, DISC_R * g, 0.0, 1.0), 1.0, light(0x12));
    }
    p.stroke(&arc(cx, cy, DISC_R - 0.5, 0.0, 1.0), 1.0, light(0x2A));
    let label = RectF { x: cx - LABEL_R, y: cy - LABEL_R, w: 2.0 * LABEL_R, h: 2.0 * LABEL_R };
    match art {
        Some(bmp) => p.image(bmp, label, LABEL_R),
        None => {
            p.circle(cx, cy, LABEL_R, theme.accent);
            p.stroke(&arc(cx, cy, LABEL_R * 0.66, 0.0, 1.0), 1.0, Rgba(0, 0, 0, 0x38));
        }
    }
    p.circle(cx, cy, HOLE_R, VINYL);
}

/// The arm, put aside: the record isn't playing.
fn draw_arm(p: &mut Painter, x: f32, cy: f32) {
    let theme = p.theme.clone();
    let metal = Rgba(theme.text.0, theme.text.1, theme.text.2, 0xB0);
    let (top, bottom) = (cy - DISC_R + 12.0, cy + DISC_R - 34.0);
    p.circle(x, top, 8.0, Rgba(metal.0, metal.1, metal.2, 0x30));
    p.stroke(&[Vector2 { x, y: top }, Vector2 { x, y: bottom }, Vector2 { x: x - 5.0, y: bottom + 14.0 }], 2.5, metal);
    p.circle(x, top, 3.5, metal);
    p.stroke(&[Vector2 { x: x - 5.0, y: bottom + 14.0 }, Vector2 { x: x - 8.5, y: bottom + 24.0 }], 6.0, metal);
}

pub(super) fn draw_pills(p: &mut Painter, r: RectF, places: &[Place], brands: &mut Brands, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let st = TextStyle { size: 12.5, weight: 600, color: theme.text, ..TextStyle::default() };
    let mut x = r.x;
    for (i, place) in places.iter().enumerate() {
        let label = place.name.as_deref().map(|n| (n, p.text_width(n, &st).ceil() + 1.0));
        let pill = RectF { x, y: r.y, w: PILL_PAD * 2.0 + PILL_ICON + label.map_or(0.0, |(_, w)| w + 7.0), h: PILL_H };
        if pill.x + pill.w > r.x + r.w {
            break;
        }
        p.round_rect(pill, PILL_H / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, PILL_ALPHA));
        let icon = RectF { x: x + PILL_PAD, y: r.y + (PILL_H - PILL_ICON) / 2.0, w: PILL_ICON, h: PILL_ICON };
        match (&place.icon, place.logo()) {
            (Some(bmp), _) => p.scaled_image(bmp, icon),
            (None, Some(b)) => brands.draw(p, b, icon),
            (None, None) => p.icon(GLYPH_APP, icon, 13.0, theme.subtext),
        }
        if let Some((name, w)) = label {
            p.text(name, RectF { x: icon.x + PILL_ICON + 7.0, w, ..pill }, &st);
        }
        hits.push(HitRegion { rect: pill, action: Action::Listen(i), drag: false });
        x += pill.w + PILL_GAP;
    }
}

pub fn draw(p: &mut Painter, area: RectF, last: Option<&Last>, places: &[Place], brands: &mut Brands, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let (cx, cy) = ((area.x + 8.0 + DISC_R).round(), (area.y + area.h / 2.0).round());
    draw_record(p, cx, cy, last.and_then(|l| l.art.as_ref()));
    draw_arm(p, cx + ARM_X, cy);
    let x = cx + ARM_X + TEXT_GAP;
    let text = RectF { x, y: cy, w: area.x + area.w - x, h: 0.0 };
    let title = TextStyle { size: 20.0, weight: 700, color: theme.text, ..TextStyle::default() };
    p.text(tr("Nothing playing"), RectF { y: cy - 52.0, h: 28.0, ..text }, &title);
    let sub = TextStyle { size: 12.5, color: theme.subtext, ..TextStyle::default() };
    p.text(&Last::second_line(last), RectF { y: cy - 23.0, h: 18.0, ..text }, &sub);
    draw_pills(p, RectF { y: cy + 13.0, h: PILL_H, ..text }, places, brands, hits);
}
