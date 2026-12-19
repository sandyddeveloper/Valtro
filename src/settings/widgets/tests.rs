use super::controls::tick_cell;
use super::*;

const R: RectF = RectF { x: 10.0, y: 10.0, w: 40.0, h: 20.0 };

#[test]
fn a_switch_slides_quickly_then_eases_into_place() {
    assert_eq!(slide(0), 0.0);
    assert_eq!(slide(SWITCH_MS), 1.0);
    assert_eq!(slide(SWITCH_MS * 4), 1.0);
    assert!(slide(SWITCH_MS / 2) > 0.7, "most of the way by halfway");
    let steps: Vec<f32> = (0..=SWITCH_MS).map(slide).collect();
    assert!(steps.windows(2).all(|w| w[1] >= w[0]), "never slides back");
}

#[test]
fn a_switch_knob_travels_from_the_left_end_to_the_right() {
    let track = RectF { x: 0.0, y: 0.0, w: SWITCH_W, h: SWITCH_H };
    let (off, _) = knob(track, 0.0, Look::Idle);
    let (on, kr) = knob(track, 1.0, Look::Idle);
    let (half, _) = knob(track, 0.5, Look::Idle);
    let r = SWITCH_H / 2.0;
    assert_eq!(off.x, r - off.w / 2.0, "off: centred on the left end");
    assert_eq!(on.x + on.w, SWITCH_W - r + kr, "on: centred on the right end");
    assert!(off.x < half.x && half.x < on.x);
    assert_eq!(off.w, on.w);
    assert!(knob(track, 0.0, Look::Hover).0.w > off.w);
}

#[test]
fn a_chosen_cards_tick_sits_halfway_down_at_its_end() {
    let card = RectF { x: 0.0, y: 100.0, w: 240.0, h: 48.0 };
    let t = tick_cell(card);
    assert_eq!(t.y + t.h / 2.0, card.y + card.h / 2.0);
    assert!(t.x + t.w <= card.x + card.w);
}

#[test]
fn a_control_lights_under_the_pointer_and_dims_while_pressed() {
    assert_eq!(Pointer::default().look(R), Look::Idle);
    assert_eq!(Pointer { at: Some((5.0, 15.0)), down: false }.look(R), Look::Idle);
    assert_eq!(Pointer { at: Some((5.0, 15.0)), down: true }.look(R), Look::Idle);
    assert_eq!(Pointer { at: Some((30.0, 15.0)), down: false }.look(R), Look::Hover);
    assert_eq!(Pointer { at: Some((30.0, 15.0)), down: true }.look(R), Look::Pressed);
    assert_eq!(Pointer { at: Some((50.0, 30.0)), down: false }.look(R), Look::Hover);
}
