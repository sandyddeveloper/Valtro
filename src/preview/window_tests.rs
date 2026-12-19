use super::content::{Body, Pixels};
use super::draw::{HEAD, LEAST, PAD, ROW_H, SHARE, back_button, body_size, buttons, fitted, lines, row_at};
use crate::layout::RectF;

const SCREEN: (f32, f32) = (1536.0, 864.0);

fn picture(w: u32, h: u32) -> Body {
    Body::Picture(Pixels { size: (w, h), data: Vec::new() })
}

#[test]
fn pictures_keep_their_shape_and_fit_the_screen() {
    let (w, h) = body_size(&picture(4000, 3000), SCREEN, 1.25);
    assert!(w <= SCREEN.0 * SHARE && h + HEAD <= SCREEN.1 * SHARE + 1.0);
    assert!((w / h - 4.0 / 3.0).abs() < 0.01);
    assert_eq!(body_size(&picture(125, 50), SCREEN, 1.25), (100.0, 40.0));
}

#[test]
fn a_small_picture_sits_in_the_middle() {
    let r = fitted((125, 50), RectF { x: 0.0, y: 0.0, w: 300.0, h: 140.0 }, 1.25);
    assert_eq!(r, RectF { x: 100.0, y: 50.0, w: 100.0, h: 40.0 });
}

#[test]
fn long_lines_go_on_below_and_empty_ones_stay() {
    assert_eq!(lines("0123456789ab\n\nx\ty", 10), ["0123456789", "ab", "", "x    y"]);
}

#[test]
fn a_click_finds_the_row_it_is_on() {
    let list = RectF { x: 24.0, y: 64.0, w: 400.0, h: 3.5 * ROW_H };
    assert_eq!(row_at(list, 3, 30.0, 64.0), Some(0));
    assert_eq!(row_at(list, 3, 30.0, 64.0 + 2.5 * ROW_H), Some(2));
    assert_eq!(row_at(list, 3, 30.0, 64.0 + 3.2 * ROW_H), None);
    assert_eq!(row_at(list, 3, 30.0, 60.0), None);
    assert_eq!(row_at(list, 3, 10.0, 70.0), None);
}

#[test]
fn the_back_button_is_left_of_the_others() {
    let (back, [open, _]) = (back_button(), buttons(LEAST.0 + 2.0 * PAD));
    assert!(back.x >= 0.0 && back.y >= 0.0 && back.y + back.h <= HEAD && back.x + back.w < open.x);
}

#[test]
fn the_buttons_are_inside_the_header() {
    let [open, close] = buttons(424.0);
    assert!(open.x + open.w <= close.x && close.x + close.w <= 424.0);
    assert!(open.y >= 0.0 && open.y + open.h <= HEAD);
}
