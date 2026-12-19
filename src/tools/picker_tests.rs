use super::picker::{Signal, label_place, part};
use crate::layout::{RectF, RectI};

const fn r(left: i32, top: i32, right: i32, bottom: i32) -> RectI {
    RectI { left, top, right, bottom }
}
const SCREEN: RectI = r(0, 0, 1920, 1080);

#[test]
fn a_click_takes_the_front_window_or_the_screen() {
    let windows = [r(100, 100, 500, 400), r(0, 0, 900, 900)];
    let at = |x, y| part(Some((x, y)), (x + 1, y), &windows, &[SCREEN], SCREEN);
    assert_eq!(at(200, 200), windows[0]);
    assert_eq!(at(50, 50), windows[1]);
    assert_eq!(at(1500, 50), SCREEN);
}

#[test]
fn a_drag_takes_the_area_in_any_direction() {
    let drag = |a, b| part(Some(a), b, &[SCREEN], &[SCREEN], SCREEN);
    assert_eq!(drag((10, 20), (110, 70)), r(10, 20, 111, 71));
    assert_eq!(drag((110, 70), (10, 20)), r(10, 20, 111, 71));
    assert_eq!(drag((0, 0), (1919, 1079)), SCREEN);
}

#[test]
fn the_size_stays_on_the_screen() {
    let screen = RectF { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
    let l = label_place(RectF { x: 10.0, y: 10.0, w: 300.0, h: 200.0 }, (80.0, 24.0), 8.0, screen);
    assert_eq!((l.x, l.y), (230.0, 218.0));
    let l = label_place(screen, (80.0, 24.0), 8.0, screen);
    assert!(l.y + l.h <= 1080.0 && l.x + l.w <= 1920.0);
    let tiny = label_place(RectF { x: 0.0, y: 0.0, w: 5.0, h: 5.0 }, (80.0, 24.0), 8.0, screen);
    assert!(tiny.x >= 0.0);
}

#[test]
fn signals_come_back_from_their_numbers() {
    assert_eq!(Signal::from_id(Signal::Up as usize), Some(Signal::Up));
    assert_eq!(Signal::from_id(0), None);
}
