//! Unit tests for atlas-invariant text placement and RTL direction detection.

use super::*;
use crate::ui::painter::text::{reads_rtl, right_to_left};
use windows::Win32::Graphics::Direct2D::ID2D1Device;

const W: u32 = 700;
const H: u32 = 40;

fn drawn(dev: &ID2D1Device, scale: f32, offset: (i32, i32), f: &dyn Fn(&mut Painter)) -> Vec<u8> {
    shot::drawn(dev, (W, H), scale, offset, Rgba(0, 0, 0, 0), f)
}

#[test]
fn text_looks_the_same_wherever_windows_puts_the_surface() {
    let dev = shot::device();
    let mut moved = Vec::new();
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for tenth in 0..10 {
            let line = RectF { x: 16.0, y: 4.0 + tenth as f32 / 10.0, w: 300.0, h: 18.0 };
            let f = |p: &mut Painter| {
                let st = TextStyle { size: 12.5, weight: 600, mono: true, ..TextStyle::default() };
                p.text("0:13", line, &st);
                p.text("-1:15:48", line, &TextStyle { align: Align::Right, ..st });
            };
            let first = drawn(&dev, scale, (0, 0), &f);
            assert!(first.iter().any(|b| *b != 0));
            for o in [(1, 1), (2, 3), (3, 2), (7, 5), (13, 11), (31, 29), (58, 61)] {
                if drawn(&dev, scale, o, &f) != first {
                    moved.push((scale, tenth, o));
                }
            }
        }
    }
    for scale in [1.0, 1.25, 1.5] {
        let at = |tenth: i32| drawn(&dev, scale, (0, 0), &|p: &mut Painter| p.text("0:13", RectF { x: 16.0, y: 4.0 + tenth as f32 / 10.0, w: 300.0, h: 18.0 }, &TextStyle { size: 12.5, ..TextStyle::default() }));
        let mut all: Vec<Vec<u8>> = (0..10).map(at).collect();
        all.dedup();
        assert!(all.len() <= 3, "{scale}");
    }
    assert!(moved.is_empty(), "{} of 350 differ", moved.len());
}

#[test]
fn hebrew_runs_right_to_left_and_the_rest_left_to_right() {
    assert!(right_to_left("מוזיקה"));
    assert!(right_to_left("+3 נוספים"));
    assert!(right_to_left("12:30 · היום"));
    assert!(!right_to_left("Spotify — שיר"));
    assert!(!right_to_left("Wi-Fi"));
    assert!(!right_to_left("42%"));
    assert!(!right_to_left(""));
    assert!(!reads_rtl("182 GB פנויים", false));
    assert!(reads_rtl("182 GB פנויים", true));
    assert!(!reads_rtl("Wi-Fi", true));
}
