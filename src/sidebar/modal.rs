//! Respective-side connected node stem & animated Pill-matched modal card
//! spawned outward from hovered/active Half-Circle Wheel sectors.

use windows::Foundation::Numerics::Vector2;

use crate::config::{BarStyleSpec, Rgba, Theme};
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::render::snow::{SnowSpec, WinterSnow};
use crate::ui::hit::HitRegion;
use crate::ui::painter::Painter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideDir {
    Left,
    Bottom,
    Right,
}

#[derive(Clone, Debug)]
pub struct ModalGeometry {
    pub dir: SideDir,
    pub p_node: Vector2,
    pub p_ctrl1: Vector2,
    pub p_ctrl2: Vector2,
    pub p_anchor: Vector2,
    pub modal: RectF,
    pub bridge: RectF,
}

pub fn modal_size(id: PanelId) -> (f32, f32) {
    match id {
        PanelId::EyeCare => (296.0, 134.0),
        PanelId::BtGrid => (312.0, 224.0),
        PanelId::Markets => (304.0, 252.0),
        PanelId::Network => (318.0, 300.0),
        PanelId::Dev => (318.0, 320.0),
        PanelId::Vitals => (308.0, 412.0),
        _ => (304.0, 232.0),
    }
}

pub fn compute_modal_geometry(
    w_dip: f32,
    h_dip: f32,
    cx: f32,
    cy: f32,
    card: RectF,
    clear_r: f32,
    mid_deg: f32,
    id: PanelId,
) -> ModalGeometry {
    let (mw, mh) = modal_size(id);
    let below_top = cy + clear_r + 22.0;
    let avail_below = (h_dip - below_top - 12.0).max(0.0);

    let dir = if (68.0..112.0).contains(&mid_deg) && mh <= avail_below {
        SideDir::Bottom
    } else if mid_deg >= 90.0 {
        SideDir::Left
    } else {
        SideDir::Right
    };

    let (p_node, modal, p_anchor, p_ctrl1, p_ctrl2) = match dir {
        SideDir::Left => {
            let p_node = Vector2 { x: card.x, y: card.y + card.h * 0.5 };
            let right_lim = (cx - clear_r - 28.0).min(p_node.x - 28.0).max(mw + 12.0);
            let mx = (right_lim - mw).max(12.0);
            let my = (p_node.y - mh * 0.42).clamp(58.0, (h_dip - mh - 12.0).max(58.0));
            let modal = RectF { x: mx, y: my, w: mw, h: mh };
            let anchor = Vector2 { x: modal.x + modal.w, y: p_node.y.clamp(modal.y + 26.0, modal.y + modal.h - 26.0) };
            let dx = (p_node.x - anchor.x) * 0.55;
            (p_node, modal, anchor, Vector2 { x: p_node.x - dx, y: p_node.y }, Vector2 { x: anchor.x + dx, y: anchor.y })
        }
        SideDir::Right => {
            let p_node = Vector2 { x: card.x + card.w, y: card.y + card.h * 0.5 };
            let mx = (cx + clear_r + 28.0).max(p_node.x + 28.0).min((w_dip - mw - 12.0).max(12.0));
            let my = (p_node.y - mh * 0.42).clamp(58.0, (h_dip - mh - 12.0).max(58.0));
            let modal = RectF { x: mx, y: my, w: mw, h: mh };
            let anchor = Vector2 { x: modal.x, y: p_node.y.clamp(modal.y + 26.0, modal.y + modal.h - 26.0) };
            let dx = (anchor.x - p_node.x) * 0.55;
            (p_node, modal, anchor, Vector2 { x: p_node.x + dx, y: p_node.y }, Vector2 { x: anchor.x - dx, y: anchor.y })
        }
        SideDir::Bottom => {
            let p_node = Vector2 { x: card.x + card.w * 0.5, y: card.y + card.h };
            let mx = (p_node.x - mw * 0.5).clamp(12.0, (w_dip - mw - 12.0).max(12.0));
            let my = below_top.min((h_dip - mh - 12.0).max(58.0));
            let modal = RectF { x: mx, y: my, w: mw, h: mh };
            let anchor = Vector2 { x: p_node.x.clamp(modal.x + 28.0, modal.x + modal.w - 28.0), y: modal.y };
            let dy = (anchor.y - p_node.y) * 0.55;
            (p_node, modal, anchor, Vector2 { x: p_node.x, y: p_node.y + dy }, Vector2 { x: anchor.x, y: anchor.y - dy })
        }
    };

    let bx0 = p_node.x.min(p_anchor.x) - 24.0;
    let by0 = p_node.y.min(p_anchor.y) - 24.0;
    let bx1 = p_node.x.max(p_anchor.x) + 24.0;
    let by1 = p_node.y.max(p_anchor.y) + 24.0;
    let bridge = RectF { x: bx0, y: by0, w: (bx1 - bx0).max(1.0), h: (by1 - by0).max(1.0) };

    ModalGeometry { dir, p_node, p_ctrl1, p_ctrl2, p_anchor, modal, bridge }
}

fn cubic(p0: Vector2, p1: Vector2, p2: Vector2, p3: Vector2, t: f32) -> Vector2 {
    let mt = 1.0 - t;
    let (mt2, t2) = (mt * mt, t * t);
    let (a, b, c, d) = (mt2 * mt, 3.0 * mt2 * t, 3.0 * mt * t2, t2 * t);
    Vector2 { x: a * p0.x + b * p1.x + c * p2.x + d * p3.x, y: a * p0.y + b * p1.y + c * p2.y + d * p3.y }
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_connector_and_modal(
    p: &mut Painter,
    theme: &Theme,
    spec: BarStyleSpec,
    modal_rad: f32,
    geo: &ModalGeometry,
    accent: Rgba,
    anim_t: f32,
    pnl: &mut Box<dyn Panel>,
    snow: Option<(SnowSpec, u64)>,
) -> (Option<(RectF, f32, f32)>, Vec<HitRegion>) {
    let e = ease_out(anim_t);
    let line_t = (e / 0.62).clamp(0.0, 1.0);
    let card_t = ((e - 0.14) / 0.86).clamp(0.0, 1.0);

    // 1. Wedge rim glowing node + progressive curved connector stem.
    p.glow(geo.p_node.x, geo.p_node.y, 13.0, Rgba(accent.0, accent.1, accent.2, 0x48));
    p.circle(geo.p_node.x, geo.p_node.y, 5.2, Rgba(0xFF, 0xFF, 0xFF, 0xF0));
    p.circle(geo.p_node.x, geo.p_node.y, 3.2, accent);

    let pts: Vec<Vector2> = (0..=18)
        .map(|s| cubic(geo.p_node, geo.p_ctrl1, geo.p_ctrl2, geo.p_anchor, (s as f32 / 18.0) * line_t))
        .collect();
    if pts.len() >= 2 {
        p.stroke(&pts, 5.5, Rgba(accent.0, accent.1, accent.2, 0x3E));
        p.stroke(&pts, 2.1, Rgba(accent.0, accent.1, accent.2, 0xEE));
    }

    if card_t <= 0.02 {
        return (None, Vec::new());
    }

    // 2. Slide toward respective side matching Composition `modal_glass` pixel-for-pixel.
    let shift = 14.0 * (1.0 - card_t);
    let (dx, dy) = match geo.dir {
        SideDir::Left => (shift, 0.0),
        SideDir::Right => (-shift, 0.0),
        SideDir::Bottom => (0.0, -shift),
    };
    let modal = RectF { x: geo.modal.x + dx, y: geo.modal.y + dy, ..geo.modal };
    let anchor = Vector2 { x: geo.p_anchor.x + dx, y: geo.p_anchor.y + dy };
    if line_t >= 0.85 {
        p.glow(anchor.x, anchor.y, 11.0, Rgba(accent.0, accent.1, accent.2, (0x55 as f32 * card_t) as u8));
        p.circle(anchor.x, anchor.y, 4.6, Rgba(0xFF, 0xFF, 0xFF, (0xEE as f32 * card_t) as u8));
        p.circle(anchor.x, anchor.y, 2.8, accent);
    }

    // In live mode, Composition `modal_glass` renders HostBackdropBrush + exact `theme.tint`;
    // in test shots without Composition, fill with `theme.tint` so visuals stay accurate.
    let rad = modal_rad.clamp(12.0, 28.0);
    if cfg!(test) {
        p.round_rect(modal, rad, Rgba(theme.tint.0, theme.tint.1, theme.tint.2, (theme.tint.3.max(0xB8) as f32 * card_t) as u8));
    }
    let sheen_c = if theme.text.0 > 128 { Rgba(0xFF, 0xFF, 0xFF, 0xFF) } else { theme.text };
    p.sheen(modal, rad, sheen_c, (spec.sheen_alpha.max(20) as f32 * card_t) as u8);
    p.round_rect_stroke(modal, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, (spec.rim_alpha.max(0x1C) as f32 * card_t) as u8));

    let mut hits = Vec::new();
    if card_t >= 0.45 {
        p.push_clip(modal);
        if let Some((mut s, now)) = snow {
            s.outer_cap = false;
            s.corner_r = rad;
            WinterSnow::paint_back(p, modal, s, now);
            WinterSnow::paint_cap(p, modal, s, now);
        }
        pnl.draw(p, modal.inset(10.0), &mut hits);
        p.pop_clip();
    }
    (Some((modal, rad, card_t)), hits)
}
