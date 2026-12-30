//! Dock layout calculation, lens swelling, hover highlights, and hit-testing.

use windows::core::Result;

use super::draw::{Look, hit_at, hits_of, paint};
use super::draw_items::{highlight_rect, tray_highlight, wide_highlight};
use super::types::{BarHit, BarScene, HOVER_ALPHA, WIDE_INSET};
use super::window::{Bar, contains, offset_in, rest_swell, size_of_rect};
use crate::config::{Rgba, StatusItem, Theme, resolved_status_order};
use crate::layout::{RectF, RectI};
use crate::log;
use crate::render::device::RenderDevice;
use crate::taskbar::geometry::Side;
use crate::taskbar::layout::{Contents, LayoutMetrics, layout_dock_with, stretch};
use crate::taskbar::lens::{GROWTH, Lens};
use crate::ui::painter::{TextCache, draw_on};

/// How much more the dock grows under the pointer (DIP), fully in.
const BUMP: f32 = 4.0;

/// The dock's bump for `lens`, in step with its effect.
fn bump(lens: &Lens) -> f32 {
    BUMP * lens.swell() / Lens::full(0.0).swell()
}

/// How thick `r` is, across a dock's length (px).
fn across(r: RectI, vertical: bool) -> i32 {
    if vertical { r.width() } else { r.height() }
}

/// A cell (window DIPs) on screen (physical px), from the window's corner.
pub(super) fn cell_on_screen(window: RectI, cell: RectF, scale: f32) -> RectI {
    let px = |v: f32| (v * scale).round() as i32;
    RectI {
        left: window.left + px(cell.x),
        top: window.top + px(cell.y),
        right: window.left + px(cell.x + cell.w),
        bottom: window.top + px(cell.y + cell.h),
    }
}

impl Bar {
    /// Only the speed changed: paints it again without laying the dock out
    /// or touching the hover highlight. The speed's width is fixed, so
    /// nothing moves; a full draw each second made the button flicker.
    pub fn set_net_rates(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme, rates: (f64, f64)) {
        let Some(scene) = &mut self.scene else { return };
        if scene.net_rates.is_none() { return; }
        scene.net_rates = Some(rates);
        self.repaint(dev, text, theme);
    }

    pub fn set_status_order(&mut self, order: &[StatusItem]) {
        self.status_order = resolved_status_order(order);
    }

    pub fn draw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme, scene: BarScene) {
        let hover = scene.hover;
        self.scene = Some(scene);
        self.lay_out();
        self.repaint(dev, text, theme);
        self.show_hover(hover, theme);
    }

    /// The next frame of the effect under the pointer.
    pub fn draw_lens(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        self.lay_out();
        self.repaint(dev, text, theme);
        // The icons moved as they grew: the highlight goes with its own,
        // never staying on the spot it was first put (a fast pointer).
        self.show_hover(self.hovered, theme);
    }

    /// Puts the dock and its parts where the scene and the lens want them.
    fn lay_out(&mut self) {
        let Some(scene) = &self.scene else { return };
        let s = self.monitor.scale;
        let vertical = self.side.is_vertical();
        let span = if vertical { self.area.height() } else { self.area.width() } as f32 / s - 2.0 * self.shoulder();
        let contents = Contents {
            no_start: !scene.start,
            tasks: scene.tasks.len(),
            tray: scene.tray.len(),
            chevron: scene.chevron.is_some(),
            search: scene.search,
            apps: scene.apps,
            workspaces: scene.workspaces.is_some(),
            mic: scene.mic.is_some(),
            lang: scene.lang.is_some(),
            net: scene.net.is_some(),
            net_speed: scene.net_rates.is_some(),
            sound: scene.sound.is_some(),
            quick: scene.quick,
            battery: scene.battery.is_some(),
            clock: scene.clock.is_some(),
            desktop: scene.desktop,
            status_order: self.status_order,
        };
        let spec = self.style.spec();
        let swell = rest_swell() + bump(&self.lens);
        let metrics = LayoutMetrics { pad: spec.pad, status_gap: spec.status_gap, button: spec.button_w * self.icons };
        let parts = layout_dock_with(self.thick + swell, span, vertical, contents, metrics);
        let parts = if self.full { stretch(&parts, span, vertical, self.top) } else { parts };
        let dock = self.dock_for(parts.len, swell);
        let rest = self.dock_for(parts.len, rest_swell());
        self.rest = Some(rest);
        let swollen = !self.lens.at_rest() || self.dock.is_some_and(|d| across(d, vertical) != across(rest, vertical));
        let res = if swollen { self.swell_to(dock, parts.len) } else { self.spring_to(dock) };
        if let Err(e) = res {
            log::debug(&format!("taskbar resize failed: {e}"));
        }
        // Into window coordinates: the window can be larger than the dock.
        let at = offset_in(dock, self.rect);
        self.laid = self.rect;
        let (dx, dy) = self.body_start();
        self.parts = parts.moved(at.x / s + dx, at.y / s + dy);
        self.hits = hits_of(&self.parts);
    }

    /// Puts the dock on `dock` at once, in a window with room for all it
    /// may still swell; back to its own size once it has gone down.
    fn swell_to(&mut self, dock: RectI, len: f32) -> Result<()> {
        if self.lens.at_rest() {
            return self.settle(dock);
        }
        let raw_win = self.dock_for(len, rest_swell() + BUMP);
        let window = self.padded_window(raw_win);
        self.dock = Some(dock);
        self.shrinking = false;
        if self.rect != window {
            self.set_window(raw_win)?;
        } else {
            self.clip(None);
        }
        let (r, sh) = (self.radius_px(), self.shoulder_px());
        self.visual.set_shape(size_of_rect(dock), offset_in(dock, self.rect), r, self.hang, sh, false)
    }

    /// Paints the last scene again, where everything already is.
    pub fn repaint(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) {
        let (Some(scene), Some(dock)) = (&self.scene, self.dock) else { return };
        let s = self.monitor.scale;
        let at = offset_in(dock, self.rect);
        let (dx, dy) = self.body_start();
        let body = RectF {
            x: at.x / s + dx,
            y: at.y / s + dy,
            w: dock.width() as f32 / s - 2.0 * dx,
            h: dock.height() as f32 / s - 2.0 * dy,
        };
        let outer_cap = self.snow.uses_outer_cap(dock, self.monitor.rect, s);
        let look = Look {
            theme,
            side: self.side,
            style: self.style,
            lens: self.lens,
            hair: 1.0 / s,
            icons: self.icons,
            radius: self.radius_dip(),
            snow: self.snow,
            outer_cap,
            drop_hint: self.drop_hint,
        };
        let res = draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, s, |p| paint(p, &self.parts, body, scene, &look));
        if let Err(e) = res {
            log::debug(&format!("taskbar draw failed: {e}"));
        }
        let frost = self.snow.enabled.then(|| self.snow.spec(self.side, self.radius_dip(), outer_cap));
        let now = if self.snow.enabled { crate::render::snow::WinterSnow::now_ms() } else { 0 };
        if let Err(e) = self.visual.paint_frost(dev, s, dock.width() as f32, theme, text, frost, now) {
            log::debug(&format!("taskbar frost cap failed: {e}"));
        }
    }
}

fn swollen_cell(r: RectF, side: Side, t: f32) -> RectF {
    match side {
        Side::Left => RectF { w: t, ..r },
        Side::Right => RectF { x: r.x + r.w - t, w: t, ..r },
        Side::Top => RectF { h: t, ..r },
        Side::Bottom => RectF { y: r.y + r.h - t, h: t, ..r },
    }
}

pub(super) fn hover_box(
    r: RectF,
    hit: BarHit,
    side: Side,
    full: Option<f32>,
    icons: f32,
    spec: crate::config::BarStyleSpec,
    thick: f32,
) -> (RectF, f32) {
    let vertical = side.is_vertical();
    let cell = match full {
        Some(t) => swollen_cell(r, side, t),
        None => r,
    };
    let app = matches!(hit, BarHit::Start | BarHit::Search | BarHit::Apps | BarHit::Workspaces | BarHit::Task(_));
    let status = matches!(
        hit,
        BarHit::Tray(_) | BarHit::Chevron | BarHit::Mic | BarHit::Sound | BarHit::Quick | BarHit::Battery | BarHit::Clock | BarHit::Lang | BarHit::Net
    );
    let grows = app && full.is_some();
    let base = if app { spec.icon / 20.0 } else { 1.0 };
    let rect = match hit {
        BarHit::Clock if spec.clock_capsule && (spec.capsule_fill > 0 || spec.capsule_stroke > 0) => {
            if vertical {
                RectF { x: cell.x + 5.0, y: cell.y - 1.0, w: (cell.w - 10.0).max(20.0), h: cell.h + 2.0 }
            } else {
                RectF { x: cell.x - 2.0, y: cell.y + 6.0, w: cell.w + 4.0, h: (cell.h - 12.0).max(20.0) }
            }
        }
        _ if status => {
            let mut hr = tray_highlight(cell, side);
            if spec.capsule_fill > 0 || spec.capsule_stroke > 0 {
                let (cell_along, cell_across) = if vertical { (cell.h, cell.w) } else { (cell.w, cell.h) };
                let cap_inset = if vertical { 5.0 } else { 6.0 };
                let max_across = (cell_across - 2.0 * (cap_inset + 2.0)).max(20.0);
                let target_across = if cell_along <= crate::taskbar::layout::TRAY_W + 4.0 {
                    max_across.min(cell_along.max(28.0))
                } else {
                    max_across
                };
                if vertical && hr.w > target_across {
                    hr.x += (hr.w - target_across) / 2.0;
                    hr.w = target_across;
                } else if !vertical && hr.h > target_across {
                    hr.y += (hr.h - target_across) / 2.0;
                    hr.h = target_across;
                }
            }
            hr
        }
        BarHit::Desktop => wide_highlight(cell, side, thick - 2.0 * WIDE_INSET),
        _ => highlight_rect(cell, side, if grows { 1.0 + GROWTH } else { 1.0 } * icons * base),
    };
    let radius = if matches!(hit, BarHit::Clock) && spec.clock_capsule && (spec.capsule_fill > 0 || spec.capsule_stroke > 0) {
        if spec.capsule_round { rect.w.min(rect.h) / 2.0 } else { 10.0 }
    } else if (spec.dot_only && app) || (spec.capsule_round && status) {
        rect.w.min(rect.h) / 2.0
    } else {
        spec.highlight_r
    };
    (rect, radius)
}

pub(super) fn hover_target_thick(lens: &Lens, thick: f32) -> Option<f32> {
    (lens.on && lens.strength > 0.0).then(|| thick + rest_swell() + BUMP)
}

impl Bar {
    /// Glides the glass highlight to the part under the pointer (or fades it).
    pub fn show_hover(&mut self, part: Option<BarHit>, theme: &Theme) {
        self.hovered = part;
        let s = self.monitor.scale;
        let full = hover_target_thick(&self.lens, self.thick);
        let spec = self.style.spec();
        let mut radius = spec.highlight_r;
        let cell = part.and_then(|hv| self.hits.iter().find(|(_, h)| *h == hv)).map(|(r, hit)| {
            let (hr, rad) = hover_box(*r, *hit, self.side, full, self.icons, spec, self.thick);
            radius = rad;
            RectF { x: hr.x * s, y: hr.y * s, w: hr.w * s, h: hr.h * s }
        });
        let c = Rgba(theme.text.0, theme.text.1, theme.text.2, HOVER_ALPHA);
        if let Err(e) = self.visual.set_highlight(cell, radius * s, c) {
            log::debug(&format!("taskbar hover failed: {e}"));
        }
        let _ = contains;
    }

    /// What is under a client point (physical px).
    pub fn hit(&self, x_px: i32, y_px: i32) -> Option<BarHit> {
        let s = self.monitor.scale;
        hit_at(&self.hits, x_px as f32 / s, y_px as f32 / s)
    }

    /// Where a part is on screen (physical px).
    pub fn part_on_screen(&self, part: BarHit) -> Option<RectI> {
        let (r, _) = self.hits.iter().find(|(_, h)| *h == part)?;
        Some(cell_on_screen(self.laid, *r, self.monitor.scale))
    }

    /// How many apps have a button; the rest are under "more".
    pub fn shown_tasks(&self) -> usize {
        self.parts.tasks.len()
    }
}
