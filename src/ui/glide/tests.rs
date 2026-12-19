//! Unit tests for smooth critically-damped scrolling and paged wheel behavior.

use super::*;

fn run(g: &mut Glide, secs: f32, fps: f32) -> Vec<f32> {
    (0..(secs * fps) as usize).map(|_| g.step(1.0 / fps)).collect()
}

#[test]
fn a_notch_moves_a_step_and_stops_there() {
    let mut g = Glide::default();
    g.wheel(-120, 48.0, 500.0);
    run(&mut g, 1.0, 60.0);
    assert!(!g.moving());
    assert_eq!(g.pos(), 48.0);
}

#[test]
fn it_never_passes_where_it_is_going() {
    let mut g = Glide::default();
    g.wheel(-360, 48.0, 500.0);
    let path = run(&mut g, 1.0, 60.0);
    assert!(path.iter().all(|p| *p <= 144.0 + 0.001));
    assert!(path.windows(2).all(|w| w[1] >= w[0]));
}

#[test]
fn it_starts_gently_and_lands_softly() {
    let mut g = Glide::default();
    g.wheel(-120, 100.0, 500.0);
    let path = run(&mut g, 0.6, 120.0);
    let moves: Vec<f32> = std::iter::once(path[0]).chain(path.windows(2).map(|w| w[1] - w[0])).collect();
    let peak = moves.iter().cloned().fold(0.0, f32::max);
    assert!(moves[0] < peak * 0.5);
    assert!(*moves.last().unwrap() < peak * 0.1);
}

#[test]
fn it_lands_at_the_end_and_not_past_it() {
    let mut g = Glide::default();
    g.wheel(-1200, 48.0, 100.0);
    assert_eq!(g.target, 100.0);
    let path = run(&mut g, 1.0, 60.0);
    assert!(path.iter().all(|p| *p <= 100.0));
    assert_eq!(g.pos(), 100.0);
    g.wheel(-120, 48.0, 100.0);
    assert!(!g.moving());
    g.wheel(120, 48.0, 100.0);
    run(&mut g, 1.0, 60.0);
    assert_eq!(g.pos(), 52.0);
}

#[test]
fn another_notch_in_the_middle_keeps_the_speed() {
    let mut g = Glide::default();
    g.wheel(-120, 100.0, 1000.0);
    run(&mut g, 0.1, 60.0);
    let (at, speed) = (g.pos(), g.speed);
    g.wheel(-120, 100.0, 1000.0);
    assert_eq!((g.pos(), g.speed), (at, speed));
    run(&mut g, 1.0, 60.0);
    assert_eq!(g.pos(), 200.0);
}

#[test]
fn turning_back_does_not_finish_the_way_it_was_going() {
    let mut g = Glide::default();
    g.wheel(-600, 50.0, 1000.0);
    run(&mut g, 0.08, 60.0);
    let at = g.pos();
    g.wheel(120, 50.0, 1000.0);
    assert_eq!(g.target, at - 50.0);
    let path = run(&mut g, 1.0, 60.0);
    assert!(path.iter().cloned().fold(0.0, f32::max) < at + 40.0);
    assert!((g.pos() - (at - 50.0)).abs() < 0.1);
}

#[test]
fn the_frame_rate_does_not_change_where_it_goes() {
    let end = |fps: f32| {
        let mut g = Glide::default();
        g.wheel(-120, 100.0, 1000.0);
        run(&mut g, 0.2, fps);
        g.pos()
    };
    assert!((end(60.0) - end(120.0)).abs() < 0.01);
}

#[test]
fn a_long_stall_does_not_throw_it_forward() {
    let mut g = Glide::default();
    g.wheel(-120, 100.0, 1000.0);
    let at = g.step(2.0);
    assert!(at <= 100.0 && at > 0.0);
}

#[test]
fn a_shorter_list_pulls_it_back_inside() {
    let mut g = Glide::default();
    g.jump(300.0);
    g.limit(120.0);
    assert_eq!(g.pos(), 120.0);
    g.wheel(-120, 50.0, 120.0);
    assert_eq!(g.target, 120.0);
}

#[test]
fn a_button_takes_the_target_one_page_on_each_press() {
    let mut g = Glide::default();
    g.shift(100.0, 1000.0);
    run(&mut g, 0.05, 60.0);
    g.shift(100.0, 1000.0);
    run(&mut g, 1.0, 60.0);
    assert_eq!(g.pos(), 200.0);
    g.shift(-900.0, 1000.0);
    run(&mut g, 1.0, 60.0);
    assert_eq!(g.pos(), 0.0);
}

#[test]
fn a_flick_is_one_page_whatever_the_number_of_notches() {
    let mut g = Glide::default();
    g.jump(300.0);
    for i in 0..8 {
        g.wheel_pages(-120, 100.0, 1000.0, 1000 + i * 15);
    }
    assert_eq!(g.target, 400.0);
    g.wheel_pages(-120, 100.0, 1000.0, 1600);
    assert_eq!(g.target, 500.0);
    g.wheel_pages(120, 100.0, 1000.0, 2200);
    assert_eq!(g.target, 400.0);
}

#[test]
fn pieces_of_a_notch_add_up_to_a_page() {
    let mut g = Glide::default();
    g.jump(300.0);
    for i in 0..3 {
        g.wheel_pages(-40, 100.0, 1000.0, 1000 + i * 10);
    }
    assert_eq!(g.target, 400.0);
    g.wheel_pages(-60, 100.0, 1000.0, 2000);
    assert_eq!(g.target, 400.0);
    g.wheel_pages(-60, 100.0, 1000.0, 2010);
    assert_eq!(g.target, 500.0);
}

#[test]
fn turning_on_and_on_goes_faster_but_only_so_fast() {
    let mut g = Glide::default();
    g.jump(0.0);
    for i in 0..200 {
        g.wheel_pages(-120, 100.0, 100_000.0, 1000 + i * 10);
    }
    let pages = g.target / 100.0;
    assert!((10.0..=20.0).contains(&pages), "{pages}");
    run(&mut g, 1.0, 60.0);
    assert_eq!(g.pos(), g.target);
}

#[test]
fn pages_stop_at_the_ends_and_jumping_stops_it_dead() {
    let mut g = Glide::default();
    g.jump(900.0);
    g.wheel_pages(-120, 100.0, 1000.0, 1000);
    g.wheel_pages(-120, 100.0, 1000.0, 2000);
    assert_eq!(g.target, 1000.0);
    g.jump(0.0);
    g.wheel_pages(120, 100.0, 1000.0, 3000);
    assert_eq!(g.target, 0.0);
    g.wheel(-120, 100.0, 1000.0);
    run(&mut g, 0.05, 60.0);
    g.jump(40.0);
    assert!(!g.moving() && g.pos() == 40.0);
}
