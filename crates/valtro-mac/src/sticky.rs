//! macOS Desktop Sticky Note overlay renderer (`valtro-gfx`).

use valtro_core::color::Rgba;
use valtro_core::geometry::RectF;
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::notes::MacNote;
use crate::ui::{ACCENT, TEXT};

pub const STICKY_W: f32 = 240.0;
pub const STICKY_H: f32 = 150.0;

pub fn draw_sticky(c: &mut Canvas, note: &MacNote) {
    c.clear();
    c.round_rect(RectF { x: 0.0, y: 0.0, w: STICKY_W, h: STICKY_H }, 18.0, Rgba(0x28, 0x24, 0x18, 0xE6));
    c.round_rect_stroke(RectF { x: 0.5, y: 0.5, w: STICKY_W - 1.0, h: STICKY_H - 1.0 }, 18.0, 1.0, Rgba(0xFF, 0xD7, 0x5E, 0x44));
    c.text("PINNED NOTE", RectF { x: 14.0, y: 10.0, w: STICKY_W - 28.0, h: 16.0 }, &TextStyle { size: 10.0, color: ACCENT, align: Align::Left });
    c.text(&note.title, RectF { x: 14.0, y: 30.0, w: STICKY_W - 28.0, h: 22.0 }, &TextStyle { size: 14.0, color: TEXT, align: Align::Left });
    c.text(&note.body, RectF { x: 14.0, y: 58.0, w: STICKY_W - 28.0, h: 76.0 }, &TextStyle { size: 12.0, color: Rgba(0xE8, 0xE6, 0xDC, 0xFF), align: Align::Left });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticky_note_renders_cleanly() {
        let mut c = Canvas::new(STICKY_W, STICKY_H, 1.0).unwrap();
        draw_sticky(&mut c, &MacNote { title: "Ship".into(), body: "Push v1.3.8".into(), pinned: true });
        assert!(c.pixels().chunks_exact(4).any(|p| p[3] > 150));
    }
}
