use super::LINKS;
use super::motion::{COLUMNS, Drag, GAP, target_slot, tile};
use super::panel::AiPanel;
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::ui::painter::TextStyle;

const AREA: RectF = RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 };

#[test]
fn every_assistant_has_a_tile_of_its_own_with_room_for_its_name() {
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("ai", 528, 202, |p| {
        AiPanel::default().draw(p, AREA, &mut hits);
        let st = TextStyle { size: 11.0, weight: 600, ..TextStyle::default() };
        for link in &LINKS {
            assert!(p.text_width(link.name, &st) <= tile(0, LINKS.len(), AREA).w, "{}", link.name);
            assert!(link.url.starts_with("https://"));
        }
    });
    let tiles: Vec<_> = hits.iter().filter(|h| matches!(h.action, crate::ui::hit::Action::Ai(_))).collect();
    assert_eq!(tiles.len(), LINKS.len());
    let last = tiles.last().unwrap().rect;
    assert!(last.x + last.w <= AREA.w + 0.01 && last.y + last.h <= AREA.h + 0.01);
}

#[test]
fn dragging_across_slots_reorders_tiles_and_keeps_gap_hysteresis() {
    let count = LINKS.len();
    let first = tile(0, count, AREA);
    let second = tile(1, count, AREA);
    let gap_x = first.x + first.w + GAP / 2.0;
    let mid_y = first.y + first.h / 2.0;
    assert_eq!(target_slot(gap_x, mid_y, 0, count, AREA), 0);
    assert_eq!(target_slot(second.x + second.w / 2.0, mid_y, 0, count, AREA), 1);

    let second_row = tile(COLUMNS + 2, count, AREA);
    assert_eq!(
        target_slot(second_row.x + second_row.w / 2.0, second_row.y + second_row.h / 2.0, 0, count, AREA),
        COLUMNS + 2
    );
    assert_eq!(target_slot(AREA.w + 40.0, AREA.h + 40.0, 0, count, AREA), count - 1);
    let last_partial = tile(14, 15, AREA);
    assert_eq!(target_slot(last_partial.x + last_partial.w + 50.0, last_partial.y + last_partial.h / 2.0, 0, 15, AREA), 14);
}

#[test]
fn displaced_tiles_glide_smoothly_and_settle_to_rest() {
    let mut panel = AiPanel::default();
    panel.area = Some(AREA);
    let count = panel.tiles.len();
    let first = tile(0, count, AREA);
    let third = tile(2, count, AREA);
    let start = (first.x + first.w / 2.0, first.y + first.h / 2.0);
    let before: Vec<String> = panel.tiles.iter().map(|item| item.key.clone()).collect();

    panel.drag = Some(Drag {
        key: before[0].clone(),
        index: 0,
        before: before.clone(),
        origin: start,
        grab: (first.w / 2.0, first.h / 2.0),
        pointer: start,
        active: false,
    });

    panel.on_press_move(start.0 + 2.0, start.1 + 1.0);
    assert!(!panel.drag.as_ref().unwrap().active);
    assert_eq!(panel.tiles[0].key, before[0]);

    panel.on_press_move(third.x + third.w / 2.0, third.y + third.h / 2.0);
    assert!(panel.drag.as_ref().unwrap().active);
    assert_eq!(panel.tiles[2].key, before[0]);
    assert_eq!(panel.tiles[0].key, before[1]);

    panel.step_motion(AREA, 0.016, true);
    let shifted = panel.motion.get(&before[1]).expect("spring tracked");
    assert!(shifted.x.pos > first.x && shifted.x.pos < tile(1, count, AREA).x);
    let lifted = panel.motion.get(&before[0]).expect("dragged spring tracked");
    assert!(lifted.lift.pos > 0.0 && lifted.lift.pos < 1.0);
    assert!(panel.tick_ms().is_some());

    panel.drag = None;
    for _ in 0..80 {
        panel.step_motion(AREA, 0.016, true);
    }
    assert!(panel.tick_ms().is_none());
    assert!(panel.floating.is_none());
    assert!(panel.motion.is_empty());
}

#[test]
fn cancelling_a_drag_restores_the_previous_order() {
    let mut panel = AiPanel::default();
    panel.area = Some(AREA);
    let count = panel.tiles.len();
    let first = tile(0, count, AREA);
    let second = tile(1, count, AREA);
    let before: Vec<String> = panel.tiles.iter().map(|item| item.key.clone()).collect();
    panel.drag = Some(Drag {
        key: before[0].clone(),
        index: 0,
        before: before.clone(),
        origin: (first.x + first.w / 2.0, first.y + first.h / 2.0),
        grab: (first.w / 2.0, first.h / 2.0),
        pointer: (first.x + first.w / 2.0, first.y + first.h / 2.0),
        active: false,
    });
    panel.on_press_move(second.x + second.w / 2.0, second.y + second.h / 2.0);
    assert_eq!(panel.tiles[1].key, before[0]);
    panel.cancel_drag();
    assert_eq!(panel.tiles.iter().map(|item| item.key.clone()).collect::<Vec<_>>(), before);
}

#[test]
#[ignore = "a picture for the README"]
fn picture_ai() {
    crate::ui::painter::shot::tab(PanelId::Ai, |p, area, hits| AiPanel::default().draw(p, area, hits));
}
