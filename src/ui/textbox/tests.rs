//! Unit tests for DirectWrite multiline text box layout, hit-testing, and scrolling.

use super::*;
use crate::ui::painter::shot;

const AREA: RectF = RectF { x: 10.0, y: 10.0, w: 120.0, h: 60.0 };

fn drawn(b: &mut TextBox) {
    shot::drawn(&shot::device(), (200, 100), 1.0, (0, 0), Rgba(0, 0, 0, 0), |p| b.draw(p, AREA, "", 13.0));
}

fn with(text: &str) -> TextBox {
    let mut b = TextBox::default();
    b.set(text);
    drawn(&mut b);
    b
}

#[test]
fn scrolling_shows_the_caret_and_no_more_than_needed() {
    assert_eq!(into_view(0.0, 10.0, 26.0, 60.0), 0.0);
    assert_eq!(into_view(0.0, 80.0, 96.0, 60.0), 36.0);
    assert_eq!(into_view(50.0, 10.0, 26.0, 60.0), 10.0);
}

#[test]
fn a_click_puts_the_caret_there_and_dragging_selects() {
    let mut b = with("one\ntwo\nthree");
    assert!(!b.press(5.0, 5.0));
    assert!(b.press(11.0, 12.0));
    assert_eq!(b.text.caret(), 0);
    b.drag(129.0, 32.0);
    assert_eq!(b.text.selected(), "one\ntwo");
    b.press(129.0, 69.0);
    assert_eq!(b.text.caret(), b.text().len());
}

#[test]
fn up_and_down_keep_to_their_column() {
    let mut b = with("long line\nx\nlong line");
    let end = b.text.caret();
    b.step(false, false);
    assert_eq!(b.text.caret(), "long line\nx".len());
    b.step(false, false);
    assert_eq!(b.text.caret(), "long line".len());
    b.step(true, false);
    b.step(true, false);
    assert_eq!(b.text.caret(), end);
    b.step(true, false);
    assert_eq!(b.text.caret(), end);
    b.text.go_to(2, false);
    b.step(false, false);
    assert_eq!(b.text.caret(), 0);
}

#[test]
fn an_empty_last_line_has_the_caret() {
    let mut b = with("one\n");
    let (x, y, h) = b.caret().unwrap();
    assert!(x < 1.0 && y >= h * 0.9);
    b.on_char('\r', HWND::default());
    drawn(&mut b);
    assert!(b.caret().unwrap().1 > y);
}

#[test]
fn home_and_end_go_by_the_lines_on_show() {
    let mut b = with("a sentence that needs several lines here");
    b.line_end(false, false);
    let start = b.text.caret();
    assert!(start > 0);
    b.step(false, false);
    b.line_end(true, false);
    assert!(b.text.caret() <= start && b.text.caret() > 0);
}

#[test]
fn long_texts_scroll_to_where_one_writes() {
    let b = with(&"line\n".repeat(40));
    assert!(b.scroll > 400.0);
}
