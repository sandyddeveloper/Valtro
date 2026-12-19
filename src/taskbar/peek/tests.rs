//! Tests for peek preview card geometry, fitting, and hit testing.

use super::*;

#[test]
fn cards_run_along_the_dock_without_touching() {
    let (v, (w, h)) = cards(3, true);
    assert!(v[0].rect.x == v[2].rect.x && v[1].rect.y >= v[0].rect.y + v[0].rect.h);
    assert_eq!(h, v[2].rect.y + v[2].rect.h + PAD);
    assert_eq!(w, CARD_W + 2.0 * PAD);
    let (row, (w, _)) = cards(3, false);
    assert!(row[0].rect.y == row[2].rect.y && w == row[2].rect.x + CARD_W + PAD);
}

#[test]
fn too_many_previews_do_not_fit() {
    assert!(fits(5, true, 864.0));
    assert!(!fits(6, true, 864.0));
    assert!(fits(6, false, 1536.0));
    assert!(!fits(0, false, 1536.0));
}

#[test]
fn a_picture_keeps_its_shape_and_is_never_enlarged() {
    let area = RectF { x: 10.0, y: 20.0, w: 200.0, h: 100.0 };
    assert_eq!(fitted((1600.0, 800.0), area), area);
    assert_eq!(fitted((800.0, 800.0), area), RectF { x: 60.0, y: 20.0, w: 100.0, h: 100.0 });
    assert_eq!(fitted((50.0, 20.0), area), RectF { x: 85.0, y: 60.0, w: 50.0, h: 20.0 });
}

#[test]
fn the_close_button_is_its_own_part_of_a_card() {
    let (c, _) = cards(2, true);
    let mid = |r: RectF| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let (x, y) = mid(c[1].close);
    assert_eq!(hit(&c, x, y), Some(PeekHit::Close(1)));
    let (x, y) = mid(c[0].picture);
    assert_eq!(hit(&c, x, y), Some(PeekHit::Open(0)));
    assert_eq!(hit(&c, 1.0, 1.0), None);
}
