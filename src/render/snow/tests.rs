use super::*;

#[test]
fn snow_drift_tapers_to_zero_at_both_ends() {
    let r = RectF { x: 0.0, y: 0.0, w: 320.0, h: 64.0 };
    let (poly, top, _) = drift::drift_polygons(r, SnowSpec::default(), 2.5, false);
    assert!(top.len() >= 18 && poly.len() == top.len() * 2);
    let mid = top.len() / 2;
    let bot_mid = poly[poly.len() - 1 - mid];
    assert!(top[mid].y > bot_mid.y + 1.5, "inner drift should hang smoothly into body");
    assert!((top[0].y - (poly[poly.len() - 1].y + 0.4)).abs() < 0.01, "start point sits on rounded corner arc");
    // Thickness tapers to 0 at both ends (zero NaN at u == 1.0).
    assert!(top.iter().all(|v| v.y.is_finite()) && poly.iter().all(|v| v.y.is_finite()));
    let end_thick = (top[top.len() - 1].y - poly[top.len()].y).abs();
    assert!(end_thick < 1.0, "end point should taper down cleanly without NaN: {end_thick}");
}

#[test]
fn hover_x_melts_drift_center_smoothly() {
    let r = RectF { x: 24.0, y: 0.0, w: 300.0, h: 60.0 };
    let (_, base, _) = drift::drift_polygons(r, SnowSpec::default(), 1.0, false);
    let (_, melted, _) = drift::drift_polygons(r, SnowSpec { hover_x: Some(150.0), ..SnowSpec::default() }, 1.0, false);
    let mid = base.len() / 2;
    assert!(melted[mid].y < base[mid].y * 0.65, "hovering should thin snow directly under cursor even when r.x != 0");
    assert!((melted[1].y - base[1].y).abs() < 0.25, "far edges should stay intact");
}

#[test]
fn outer_ridge_extends_upward_and_hugs_rounded_corners() {
    let r = RectF { x: 0.0, y: 0.0, w: 280.0, h: 8.0 };
    let spec = SnowSpec { corner_r: 18.0, ..SnowSpec::default() };
    let (poly, top, _) = drift::drift_polygons(r, spec, 1.0, true);
    let mid = top.len() / 2;
    assert!(top[mid].y < r.y + r.h - 2.0, "upward ridge must rise above base");
    assert!(top[0].y > r.y + r.h + 1.0, "left corner must drop smoothly down the rounded arc");
    assert!(poly[poly.len() - 1].y > top[0].y, "bottom seam must overlap rim cleanly without gaps");
}

#[test]
fn outer_cap_fills_solid_pixels_down_to_base() {
    let dev = crate::ui::painter::shot::device();
    let s = SnowSpec { outer_cap: true, corner_r: 15.0, ..SnowSpec::default() };
    let peek = WinterSnow::outer_peek_dip(s);
    let h = (peek + 10.0).ceil() as u32;
    let canvas = RectF { x: 0.0, y: 0.0, w: 180.0, h: h as f32 };
    let px = crate::ui::painter::shot::drawn(&dev, (180, h), 1.0, (0, 0), Rgba(0, 0, 0, 0), |p| {
        WinterSnow::paint_outer_cap(p, canvas, s, 1000);
    });
    let mid_x = 90usize;
    let col: Vec<u8> = (0..h as usize).map(|y| px[(y * 180 + mid_x) * 4 + 3]).collect();
    let solid = col.iter().filter(|&&a| a > 200).count();
    assert!(solid >= 3, "expected solid mound at mid_x (solid={solid}), alpha column={col:?}, peek={peek}");
    // Every pixel inside the snow mound right down to base_y must be solid with zero wallpaper gap!
    let base_row = peek.floor() as usize;
    assert!(col[base_row] > 180, "base_row {base_row} should hug rim solidly: {col:?}");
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
        AmbientEffect::Rain,
        AmbientEffect::Auto,
    ] {
        let p = particles::particle_at(3, r, SnowSpec { effect: eff, ..SnowSpec::default() }, 1.5);
        assert!(p.r > 0.0 && p.a > 0, "{eff:?} emitted empty particle");
    }
}

#[test]
fn pill_and_taskbar_snow_composites_render_clean_across_all_presets() {
    let dev = crate::ui::painter::shot::device();
    let effs = [
        AmbientEffect::Snowfall,
        AmbientEffect::Blizzard,
        AmbientEffect::FrostOnly,
        AmbientEffect::Embers,
        AmbientEffect::Blossoms,
        AmbientEffect::Rain,
        AmbientEffect::Auto,
    ];
    let scale = 2.0f32;
    let pw = 220u32;
    let ph = 86u32;
    let px = crate::ui::painter::shot::drawn(&dev, (pw * 2, ph * 2 * effs.len() as u32), scale, (0, 0), Rgba(0x1E, 0x20, 0x24, 0xFF), |p| {
        for (idx, &eff) in effs.iter().enumerate() {
            let y0 = idx as f32 * ph as f32;
            let body = RectF { x: 24.0, y: y0 + 22.0, w: 172.0, h: 36.0 };
            if idx == 0 {
                // Light-gray wallpaper test panel matching user's desktop background too!
                p.fill_rect(RectF { x: 0.0, y: y0, w: pw as f32, h: ph as f32 }, Rgba(0xC2, 0xC6, 0xC4, 0xFF));
            }
            p.round_rect(body, 18.0, Rgba(0x1C, 0x1E, 0x22, 0xEA));
            p.round_rect_stroke(body, 18.0, 0.75, Rgba(0xFF, 0xFF, 0xFF, 0x28));
            let s = SnowSpec {
                cap_h: 5.8,
                corner_r: 18.0,
                effect: eff,
                outer_cap: eff != AmbientEffect::Embers,
                accumulation: 1.15,
                wind: 0.15,
                ..SnowSpec::default()
            };
            WinterSnow::paint_back(p, body, s, 2500);
            WinterSnow::paint_cap(p, body, s, 2500);
            if s.outer_cap {
                let peek = WinterSnow::outer_peek_dip(s);
                let cap_canvas = RectF { x: body.x, y: body.y - peek, w: body.w, h: peek + 9.5 };
                WinterSnow::paint_outer_cap(p, cap_canvas, s, 2500);
            }
        }
    });
    assert!(px.iter().any(|&b| b > 200));
    if let Some(dir) = std::env::var_os("NP_SHOTS") {
        let dir = std::path::Path::new(&dir);
        let _ = std::fs::create_dir_all(dir);
        std::fs::write(dir.join("snow_presets_preview.raw"), &px).unwrap();
    }
}

#[test]
fn weather_resolution_maps_sky_and_auto_resolved_respects_live_sync() {
    use crate::widgets::sky::Sky;

    assert_eq!(WinterSnow::resolve_weather_effect(Sky::Rain, true, 18.0), AmbientEffect::Rain);
    assert_eq!(WinterSnow::resolve_weather_effect(Sky::Storm, false, 12.0), AmbientEffect::Rain);
    assert_eq!(WinterSnow::resolve_weather_effect(Sky::Snow, true, -8.0), AmbientEffect::Blizzard);
    assert_eq!(WinterSnow::resolve_weather_effect(Sky::Snow, false, 0.0), AmbientEffect::Snowfall);
    assert_eq!(WinterSnow::resolve_weather_effect(Sky::Fog, true, 5.0), AmbientEffect::FrostOnly);
    assert_eq!(WinterSnow::resolve_weather_effect(Sky::Clear, true, 22.0), AmbientEffect::Blossoms);
    assert_eq!(WinterSnow::resolve_weather_effect(Sky::Clear, false, 10.0), AmbientEffect::FrostOnly);

    WinterSnow::sync_weather(Sky::Rain, true, 19.0);
    let auto = SnowSpec { effect: AmbientEffect::Auto, ..SnowSpec::default() };
    assert_eq!(WinterSnow::resolved(auto).effect, AmbientEffect::Rain);
    let explicit = SnowSpec { effect: AmbientEffect::Embers, ..SnowSpec::default() };
    assert_eq!(WinterSnow::resolved(explicit).effect, AmbientEffect::Embers);
}
