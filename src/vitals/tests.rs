//! Unit tests for Vitals telemetry math, capability modeling, adaptive Cooldown, and UI hit targets.

use std::collections::VecDeque;

use super::actions::{VitalsAction, VitalsState};
use super::card::{draw_vitals, heat_color, mem_pct};
use super::fan::adaptive_cooldown_pct;
use super::fps::{FrameMath, low_1pct, median_fps};
use super::thermal::{is_ram_sensor_name, tenth_kelvin_to_c};
use super::{FanMode, FanSupport, FpsSource, Ring, VitalsSample, format_model_name};
use crate::layout::RectF;
use crate::ui::hit::Action;

#[test]
fn tenth_kelvin_converts_and_filters_outliers() {
    let c = tenth_kelvin_to_c(3502.0).unwrap();
    assert!((c - 77.05).abs() < 0.05);
    assert!(tenth_kelvin_to_c(0.0).is_none());
    assert!(tenth_kelvin_to_c(99999.0).is_none());
}

#[test]
fn ram_zone_detection_identifies_dimm_and_ignores_chassis() {
    assert!(is_ram_sensor_name(r"\_TZ.DIMM"));
    assert!(is_ram_sensor_name("DDR5 Temperature"));
    assert!(is_ram_sensor_name("Memory Module"));
    assert!(!is_ram_sensor_name(r"\_TZ.THRM"));
    assert!(!is_ram_sensor_name("CPU Package"));
}

#[test]
fn frame_math_computes_avg_and_one_percent_low() {
    let mut math = FrameMath::default();
    let mut deltas = vec![8.33f32; 99];
    deltas.push(25.0);
    math.record_deltas(&deltas);
    let (cur, avg, low) = math.push_sample(115.0);
    assert_eq!(cur, 115.0);
    assert!((avg - 115.0).abs() < 0.01);
    assert!((low - 40.0).abs() < 0.5);

    let tiny = VecDeque::from([16.6, 16.6]);
    assert!(low_1pct(&tiny).is_none());
}

#[test]
fn adaptive_cooldown_ramps_with_heat_above_target() {
    assert_eq!(adaptive_cooldown_pct(80.0, 55), 100);
    assert_eq!(adaptive_cooldown_pct(66.0, 55), 90);
    assert_eq!(adaptive_cooldown_pct(59.0, 55), 80);
    assert_eq!(adaptive_cooldown_pct(56.0, 55), 70);
    assert_eq!(adaptive_cooldown_pct(50.0, 55), 55);
}

#[test]
fn model_formatter_and_ring_behave_consistently() {
    assert_eq!(format_model_name("HP", "HP Pavilion Gaming Laptop 15-ec2xxx"), "HP Pavilion Gaming Laptop 15-ec2xxx");
    assert_eq!(format_model_name("LENOVO", "82JQ"), "LENOVO 82JQ");
    let mut r = Ring::default();
    r.push(30.0);
    let pts = r.points(60.0);
    assert_eq!(pts.len(), super::VITALS_HISTORY);
    assert!((pts[0] - 0.5).abs() < 0.01);
    assert!((mem_pct(8, 16) - 50.0).abs() < 0.01);
    assert_ne!(heat_color(Some(88.0)), heat_color(Some(50.0)));
}

#[test]
fn vitals_cards_render_unsupported_and_controllable_laptop_states_cleanly() {
    let mut st = VitalsState { cooldown_target_c: 55, ..VitalsState::default() };
    st.record(VitalsSample {
        fps: 120.0,
        fps_avg: 118.0,
        fps_low_1pct: 92.0,
        fps_source: FpsSource::AppEtw,
        fps_target_app: Some("game".into()),
        system_temp_c: Some(77.0),
        gpu_temp_c: Some(48.0),
        ram_temp_c: None,
        ram_used: 8 * (1 << 30),
        ram_total: 16 * (1 << 30),
        fan_support: FanSupport::Unsupported { model: "HP Pavilion 15".into() },
        ..VitalsSample::default()
    });
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("vitals_unsupported", 560, 196, |p| {
        draw_vitals(p, RectF { x: 0.0, y: 0.0, w: 560.0, h: 196.0 }, &st, &mut hits);
    });
    assert!(hits.iter().any(|h| matches!(h.action, Action::Vitals(VitalsAction::ResolveSensors))));
    assert!(hits.iter().any(|h| matches!(h.action, Action::Vitals(VitalsAction::TogglePowerCooldown))));

    let mut st2 = VitalsState { fan_mode: FanMode::Manual(85), cooldown_target_c: 55, ..VitalsState::default() };
    st2.record(VitalsSample {
        fps: 60.0,
        fps_avg: 60.0,
        fps_low_1pct: 58.0,
        fps_source: FpsSource::Compositor,
        system_temp_c: Some(68.0),
        ram_temp_c: Some(42.0),
        fan_rpm: Some(3200),
        fan_pct: Some(85),
        fan_support: FanSupport::Controllable { backend: "ASUS WMI".into(), count: 1 },
        fan_mode: FanMode::Manual(85),
        ..VitalsSample::default()
    });
    let mut hits2 = Vec::new();
    crate::ui::painter::shot::take("vitals_controllable", 560, 196, |p| {
        draw_vitals(p, RectF { x: 0.0, y: 0.0, w: 560.0, h: 196.0 }, &st2, &mut hits2);
    });
    assert!(hits2.iter().any(|h| matches!(h.action, Action::Vitals(VitalsAction::ToggleCooldown))));
    assert!(hits2.iter().any(|h| h.drag && matches!(h.action, Action::Vitals(VitalsAction::FanSlider))));
}

#[test]
fn median_fps_matches_60hz_and_stacked_sidebar_vitals_keeps_all_hits() {
    let f60 = median_fps(&[16.6667; 24]).unwrap();
    assert!((f60 - 60.0).abs() < 0.2, "expected ~60 FPS, got {f60}");
    let mut mixed = vec![16.67; 20];
    mixed.extend_from_slice(&[2.2, 3.1]);
    let mf = median_fps(&mixed).unwrap();
    assert!((mf - 60.0).abs() < 0.5, "burst outliers shouldn't inflate median FPS: {mf}");

    let mut st = VitalsState { cooldown_target_c: 55, ..VitalsState::default() };
    st.record(VitalsSample {
        fps: 60.0, fps_avg: 60.0, fps_low_1pct: 58.0, fps_source: FpsSource::AppEtw,
        fps_target_app: Some("game".into()), system_temp_c: Some(66.1), gpu_temp_c: Some(46.0),
        ram_used: 11 * (1 << 30), ram_total: 16 * (1 << 30),
        fan_support: FanSupport::Unsupported { model: "HP Pavilion Gaming Laptop 15-ec2xxx".into() },
        ..VitalsSample::default()
    });
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("vitals_sidebar_stacked", 322, 402, |p| {
        draw_vitals(p, RectF { x: 0.0, y: 0.0, w: 322.0, h: 402.0 }, &st, &mut hits);
    });
    assert!(hits.iter().any(|h| matches!(h.action, Action::Vitals(VitalsAction::TogglePowerCooldown))));
    assert!(hits.iter().any(|h| matches!(h.action, Action::Vitals(VitalsAction::ResolveSensors))));
}

#[test]
#[ignore = "reads live local hardware sensors"]
fn live_laptop_hardware_probe() {
    let model = super::laptop_model();
    let mut fps = super::fps::FpsReader::open();
    let thermal = super::thermal::ThermalReader::open();
    let mut fan = super::fan::FanController::open(FanMode::Auto, false, 55);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let f = fps.sample();
    let t = thermal.sample(fan.uses_lhm());
    let (rpm, pct) = fan.step(t.system_temp_c.or(t.gpu_temp_c));
    println!(
        "MODEL={model} FPS={:.1}({:?}) SYS={:?} GPU={:?} RAM_TEMP={:?} RAM_GB={:.1}/{:.1} FAN_SUPPORT={:?} RPM={:?} PCT={:?}",
        f.fps, f.source, t.system_temp_c, t.gpu_temp_c, t.ram_temp_c,
        t.ram_used as f64 / (1u64 << 30) as f64,
        t.ram_total as f64 / (1u64 << 30) as f64,
        fan.support, rpm, pct
    );
    assert!(!model.is_empty());
    assert!(t.ram_total > 0);
}
