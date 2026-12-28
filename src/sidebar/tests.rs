//! Unit & visual render tests for the Centered Half-Circle Wheel, Lens hover zoom,
//! and respective-side connected node modal placement.

use super::modal::{SideDir, modal_size};
use super::wheel::{
    DEFAULT_H, DEFAULT_W, WHEEL_SLOT, WheelCmd, WheelHit, controls_rects, draw_wheel, hit_at,
    lens_target_at, modal_geometry_for, wedge_angles, wheel_center,
};
use super::{desired_ids, make_panel};
use crate::config::{Config, Theme, WheelTrigger, parse};
use crate::layout::RectF;
use crate::panels::PanelId;
use crate::taskbar::lens::{GROWTH, Lens};

#[test]
fn wheel_trigger_defaults_hover_only_and_parses_click_and_both() {
    let def = parse("").unwrap();
    assert_eq!(def.sidebar.trigger, WheelTrigger::Hover);
    assert!(def.sidebar.click_outside_close);
    assert!(def.sidebar.trigger.allows_hover() && !def.sidebar.trigger.allows_click());

    let click = parse("[sidebar]\ntrigger = \"click\"").unwrap();
    assert_eq!(click.sidebar.trigger, WheelTrigger::Click);
    assert!(!click.sidebar.trigger.allows_hover() && click.sidebar.trigger.allows_click());

    let both = parse("[sidebar]\ntrigger = \"both\"").unwrap();
    assert_eq!(both.sidebar.trigger, WheelTrigger::Both);
    assert!(both.sidebar.trigger.allows_hover() && both.sidebar.trigger.allows_click());
}

#[test]
fn connected_modals_spawn_on_respective_sides_without_overlapping_wheel() {
    let mut cfg = Config::default();
    cfg.sidebar.vitals = crate::config::WidgetPlace::Sidebar;
    let panels: Vec<_> = desired_ids(&cfg).into_iter().map(make_panel).collect();
    assert_eq!(panels.len(), 6);

    let (cx, cy) = wheel_center(DEFAULT_W, DEFAULT_H);
    for (i, pnl) in panels.iter().enumerate() {
        let (hi, lo) = wedge_angles(i, panels.len());
        let mid = (hi + lo) * 0.5;
        let geo = modal_geometry_for(DEFAULT_W, DEFAULT_H, i, panels.len(), pnl.id());
        let (ew, eh) = modal_size(pnl.id());
        assert_eq!((geo.modal.w, geo.modal.h), (ew, eh));
        assert!(geo.modal.x >= 12.0 && geo.modal.x + geo.modal.w <= DEFAULT_W - 11.9);
        assert!(geo.modal.y >= 58.0 && geo.modal.y + geo.modal.h <= DEFAULT_H - 11.9);
        match geo.dir {
            SideDir::Left => assert!(geo.modal.x + geo.modal.w < cx - 200.0, "left modal must clear wheel for {mid}"),
            SideDir::Right => assert!(geo.modal.x > cx + 200.0, "right modal must clear wheel for {mid}"),
            SideDir::Bottom => assert!(geo.modal.y >= cy + 200.0, "bottom modal must sit below wheel for {mid}"),
        }
    }

    // Center-left card opens on Left side & renders Lens zoom + connected node modal cleanly.
    assert_eq!(modal_geometry_for(DEFAULT_W, DEFAULT_H, 0, panels.len(), PanelId::Network).dir, SideDir::Left);
    assert_eq!(modal_geometry_for(DEFAULT_W, DEFAULT_H, panels.len() - 1, panels.len(), PanelId::EyeCare).dir, SideDir::Right);

    let mut mut_panels = panels;
    let target = lens_target_at(cx - 200.0, cy + 20.0, DEFAULT_W, DEFAULT_H, mut_panels.len()).unwrap();
    let lens = Lens::full(target);
    assert!((lens.scale(target, WHEEL_SLOT) - (1.0 + GROWTH)).abs() < 1e-4);
    let (_, set_r, cls_r) = controls_rects(DEFAULT_W, DEFAULT_H);
    assert_eq!(hit_at(set_r.x + 15.0, set_r.y + 15.0, DEFAULT_W, DEFAULT_H, mut_panels.len(), &lens), WheelHit::Cmd(WheelCmd::Settings));
    assert_eq!(hit_at(cls_r.x + 15.0, cls_r.y + 15.0, DEFAULT_W, DEFAULT_H, mut_panels.len(), &lens), WheelHit::Cmd(WheelCmd::Close));
    assert!(matches!(hit_at(cx - 200.0, cy + 20.0, DEFAULT_W, DEFAULT_H, mut_panels.len(), &lens), WheelHit::Wedge(0)));

    let theme = Theme::default();
    let spec = cfg.taskbar.style.spec();
    let full = RectF { x: 0.0, y: 0.0, w: DEFAULT_W, h: DEFAULT_H };
    crate::ui::painter::shot::take("sidebar_wheel_connected_left", DEFAULT_W as u32, DEFAULT_H as u32, |p| {
        let frame = draw_wheel(p, full, &theme, spec, 20.0, &mut mut_panels, &lens, Some(0), Some(0), None, 1.0, None);
        assert!(frame.modal.is_some());
    });
}

#[test]
fn paper_fold_plan_targets_pill_center_without_clipping() {
    use super::fold::{compute_fold_plan, effective_pill_rect};
    use crate::layout::RectI;

    let monitor = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let wheel = RectI { left: 440, top: 246, right: 1480, bottom: 834 };
    let pill = effective_pill_rect(RectI::default(), monitor, 1.0);
    let hub = wheel_center(DEFAULT_W, DEFAULT_H);
    let plan = compute_fold_plan(wheel, pill, hub, 1.0);

    // Union covers both wheel and pill so the folded sheet never clips mid-flight.
    assert!(plan.union.top <= pill.top && plan.union.bottom >= wheel.bottom);
    assert!(plan.union.left <= wheel.left && plan.union.right >= wheel.right);
    // Landing offset maps hub dead-center into the Pill center.
    let pill_cx = (pill.left + pill.right) as f32 * 0.5;
    let pill_cy = (pill.top + pill.bottom) as f32 * 0.5;
    assert!((plan.union.left as f32 + plan.end_off.x + plan.hub_px.x - pill_cx).abs() < 0.01);
    assert!((plan.union.top as f32 + plan.end_off.y + plan.hub_px.y - pill_cy).abs() < 0.01);
    assert!(plan.pill_scale.y < plan.pill_scale.x);
}
