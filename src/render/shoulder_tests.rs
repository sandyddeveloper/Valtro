//! Unit tests for concave shoulder geometry and body clipping.

use super::*;

fn on_circle(p: Vector2, cx: f32, cy: f32, r: f32) -> bool {
    (((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt() - r).abs() < 0.01
}

#[test]
fn left_shoulder_hugs_the_top_and_its_inner_side() {
    let p = shoulder_points(10.0, true);
    assert_eq!((p[0].x, p[0].y), (0.0, 0.0));
    assert_eq!((p[2].x, p[2].y), (10.0, 10.0));
    let mid = p[2 + 12];
    let d = (mid.x * mid.x + (mid.y - 10.0) * (mid.y - 10.0)).sqrt();
    assert!((d - 10.0).abs() < 0.01, "{d}");
    assert!(p.iter().all(|v| (0.0..=10.0).contains(&v.x) && (0.0..=10.0).contains(&v.y)));
}

#[test]
fn top_pieces_are_the_original_shoulders() {
    assert_eq!(shoulder_piece(Edge::Top, 10.0, true), shoulder_points(10.0, true));
    assert_eq!(shoulder_piece(Edge::Top, 10.0, false), shoulder_points(10.0, false));
}

#[test]
fn each_edge_fills_along_the_screen_edge_and_hollows_away_from_it() {
    let cases = [
        (Edge::Bottom, true, [(0.0, 10.0), (10.0, 10.0)], (0.0, 0.0)),
        (Edge::Left, true, [(0.0, 0.0), (0.0, 10.0)], (10.0, 0.0)),
        (Edge::Left, false, [(0.0, 10.0), (0.0, 0.0)], (10.0, 10.0)),
        (Edge::Right, true, [(10.0, 0.0), (10.0, 10.0)], (0.0, 0.0)),
        (Edge::Right, false, [(10.0, 10.0), (10.0, 0.0)], (0.0, 10.0)),
    ];
    for (edge, first, along, (cx, cy)) in cases {
        let p = shoulder_piece(edge, 10.0, first);
        assert_eq!([(p[0].x, p[0].y), (p[1].x, p[1].y)], along, "{edge:?} {first}");
        assert!(on_circle(p[2 + 12], cx, cy, 10.0), "{edge:?} {first}: {:?}", p[14]);
        assert!(p.iter().all(|v| (0.0..=10.0).contains(&v.x) && (0.0..=10.0).contains(&v.y)));
    }
}

#[test]
fn pieces_sit_at_the_two_ends_of_the_body_on_its_edge() {
    assert_eq!((shoulder_corner(Edge::Top, true), shoulder_corner(Edge::Top, false)), ((0.0, 0.0), (1.0, 0.0)));
    assert_eq!((shoulder_corner(Edge::Bottom, true), shoulder_corner(Edge::Bottom, false)), ((0.0, 1.0), (1.0, 1.0)));
    assert_eq!((shoulder_corner(Edge::Left, true), shoulder_corner(Edge::Left, false)), ((0.0, 0.0), (0.0, 1.0)));
    assert_eq!((shoulder_corner(Edge::Right, true), shoulder_corner(Edge::Right, false)), ((1.0, 0.0), (1.0, 1.0)));
}

#[test]
fn the_body_runs_past_its_edge_and_between_its_shoulders() {
    let size = Vector2 { x: 100.0, y: 40.0 };
    let v = |x: f32, y: f32| Vector2 { x, y };
    assert_eq!(body_clip(Some(Edge::Top), size, 12.0, 8.0), (v(8.0, -12.0), v(84.0, 52.0)));
    assert_eq!(body_clip(Some(Edge::Bottom), size, 12.0, 8.0), (v(8.0, 0.0), v(84.0, 52.0)));
    let tall = Vector2 { x: 40.0, y: 100.0 };
    assert_eq!(body_clip(Some(Edge::Left), tall, 12.0, 8.0), (v(-12.0, 8.0), v(52.0, 84.0)));
    assert_eq!(body_clip(Some(Edge::Right), tall, 12.0, 8.0), (v(0.0, 8.0), v(52.0, 84.0)));
    assert_eq!(body_clip(None, size, 12.0, 0.0), (v(0.0, 0.0), size));
}

#[test]
fn right_shoulder_mirrors_the_left() {
    let l = shoulder_points(10.0, true);
    let r = shoulder_points(10.0, false);
    for (a, b) in l.iter().zip(&r) {
        assert!((a.x - (10.0 - b.x)).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4);
    }
}
