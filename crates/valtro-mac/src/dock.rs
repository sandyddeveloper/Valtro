//! macOS Floating Glass Dock (`NSPanel` bottom bar listing running apps + status).

use valtro_core::color::Rgba;
use valtro_core::geometry::RectF;
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::ui::{ACCENT, CARD, TEXT};

pub const DOCK_H: f32 = 44.0;

pub fn dock_frame(screen: RectF, items: usize) -> RectF {
    let w = (160.0 + items as f32 * 84.0).clamp(240.0, (screen.w - 40.0).max(240.0));
    let x = screen.x + (screen.w - w) / 2.0;
    let y = screen.y + 10.0;
    RectF { x, y, w, h: DOCK_H }
}

pub fn draw_dock(c: &mut Canvas, w: f32, apps: &[String], clock: &str) {
    c.clear();
    c.round_rect(RectF { x: 0.0, y: 0.0, w, h: DOCK_H }, DOCK_H / 2.0, Rgba(0x14, 0x15, 0x19, 0xCC));
    c.round_rect_stroke(RectF { x: 0.5, y: 0.5, w: w - 1.0, h: DOCK_H - 1.0 }, DOCK_H / 2.0, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x24));

    let mut x = 12.0;
    for app in apps {
        let bw = (c.text_width(app, 11.5) + 18.0).clamp(52.0, 110.0);
        if x + bw > w - 84.0 {
            break;
        }
        let r = RectF { x, y: 7.0, w: bw, h: 30.0 };
        c.round_rect(r, 15.0, CARD);
        c.text(app, RectF { x: r.x + 6.0, w: r.w - 12.0, ..r }, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
        x += bw + 6.0;
    }
    c.text(clock, RectF { x: w - 76.0, y: 0.0, w: 64.0, h: DOCK_H }, &TextStyle { size: 12.0, color: ACCENT, align: Align::Right });
}

#[cfg(target_os = "macos")]
pub fn running_app_names(limit: usize) -> Vec<String> {
    use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};
    let ws = NSWorkspace::sharedWorkspace();
    ws.runningApplications()
        .iter()
        .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
        .filter_map(|a| a.localizedName().map(|n| n.to_string()))
        .take(limit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_frame_centers_at_bottom_and_renders() {
        let f = dock_frame(RectF { x: 0.0, y: 0.0, w: 1440.0, h: 900.0 }, 4);
        assert_eq!(f.y, 10.0);
        let mut c = Canvas::new(f.w, DOCK_H, 1.0).unwrap();
        draw_dock(&mut c, f.w, &["Finder".into(), "Safari".into(), "Spotify".into()], "17:42");
        assert!(c.pixels().chunks_exact(4).any(|p| p[3] > 150));
    }
}
