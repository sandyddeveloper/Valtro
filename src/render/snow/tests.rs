use super::*;

#[test]
fn snow_drift_tapers_to_zero_at_both_ends() {
    let r = RectF { x: 0.0, y: 0.0, w: 320.0, h: 64.0 };
    let (under, main, _) = drift::drift_polygons(r, SnowSpec::default(), 2.5, false);
    assert!(main.len() >= 18);
    let mid = main[main.len() / 2];
    assert!(mid.y > r.y + 1.5 && under[main.len() / 2].y >= mid.y);
    assert!((main[0].y - r.y).abs() < 0.01);
}

#[test]
fn hover_x_melts_drift_center_smoothly() {
    let r = RectF { x: 0.0, y: 0.0, w: 300.0, h: 60.0 };
    let base = drift::drift_polygons(r, SnowSpec::default(), 1.0, false).1;
    let melted = drift::drift_polygons(r, SnowSpec { hover_x: Some(150.0), ..SnowSpec::default() }, 1.0, false).1;
    let mid = base.len() / 2 - 1;
    assert!(melted[mid].y < base[mid].y * 0.65, "hovering should thin snow directly under cursor");
    assert!((melted[1].y - base[1].y).abs() < 0.25, "far edges should stay intact");
}

#[test]
fn outer_ridge_extends_upward_above_base() {
    let r = RectF { x: 0.0, y: 0.0, w: 280.0, h: 8.0 };
    let (_under, main, _) = drift::drift_polygons(r, SnowSpec::default(), 1.0, true);
    let mid = main[main.len() / 2 - 1];
    assert!(mid.y < r.y + r.h - 2.0, "upward ridge must rise above base");
}

#[test]
fn all_ambient_presets_emit_distinct_particles() {
    let r = RectF { x: 0.0, y: 0.0, w: 320.0, h: 80.0 };
    for eff in [
        AmbientEffect::Snowfall,
        AmbientEffect::Blizzard,
        AmbientEffect::FrostOnly,
        AmbientEffect::Embers,
        AmbientEffect::Blossoms,
    ] {
        let p = particles::particle_at(3, r, SnowSpec { effect: eff, ..SnowSpec::default() }, 1.5);
        assert!(p.r > 0.0 && p.a > 0, "{eff:?} emitted empty particle");
    }
}
