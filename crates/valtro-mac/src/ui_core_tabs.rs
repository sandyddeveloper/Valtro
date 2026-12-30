//! Rendering helpers for macOS Music, Vitals, Controls, and Todo tabs.

use valtro_core::color::Rgba;
use valtro_core::geometry::RectF;
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::ui::{ACCENT, CARD, GREEN, MacAction, MacHit, MacIslandState, SUBTEXT, TEXT};

pub(crate) fn draw_music_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let Some(t) = st.track.clone() else {
        c.text("Nothing playing on Spotify or Apple Music", RectF { x: b.x + 16.0, y: b.y + 34.0, w: b.w - 32.0, h: 24.0 }, &TextStyle { size: 14.0, color: TEXT, align: Align::Center });
        let btn = RectF { x: b.x + (b.w - 140.0) / 2.0, y: b.y + 78.0, w: 140.0, h: 34.0 };
        c.round_rect(btn, 17.0, GREEN);
        c.text("Open Spotify", btn, &TextStyle { size: 13.0, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: btn, action: MacAction::OpenSpotify });
        return;
    };
    c.text(&t.title, RectF { x: b.x + 18.0, y: b.y + 16.0, w: b.w - 36.0, h: 24.0 }, &TextStyle { size: 16.0, color: TEXT, align: Align::Left });
    c.text(&format!("{} · {}", t.artist, t.app), RectF { x: b.x + 18.0, y: b.y + 44.0, w: b.w - 36.0, h: 20.0 }, &TextStyle { size: 13.0, color: ACCENT, align: Align::Left });

    let btns = [
        ("Prev", MacAction::PrevTrack, false),
        (if t.playing { "Pause" } else { "Play" }, MacAction::PlayPause, true),
        ("Next", MacAction::NextTrack, false),
        (if t.shuffling { "Shuffle On" } else { "Shuffle" }, MacAction::ToggleShuffle, t.shuffling),
        (if t.repeating { "Loop On" } else { "Loop" }, MacAction::ToggleRepeat, t.repeating),
        ("Search", MacAction::ToggleSearch, st.search_open),
    ];
    let mut x = b.x + 18.0;
    for (lbl, act, lit) in btns {
        let bw = (c.text_width(lbl, 11.5) + 18.0).ceil();
        let r = RectF { x, y: b.y + 84.0, w: bw, h: 28.0 };
        c.round_rect(r, 14.0, if lit { ACCENT } else { Rgba(0xFF, 0xFF, 0xFF, 0x1E) });
        c.text(lbl, r, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: r, action: act });
        x += bw + 8.0;
    }
    if st.search_open {
        let sr = RectF { x: b.x + 18.0, y: b.y + 124.0, w: b.w - 36.0, h: 30.0 };
        c.round_rect(sr, 15.0, Rgba(0xFF, 0xFF, 0xFF, 0x1E));
        let msg = if st.search_query.is_empty() { "Type to search Spotify (click Search again to open)..." } else { st.search_query.as_str() };
        c.text(msg, RectF { x: sr.x + 12.0, w: sr.w - 24.0, ..sr }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
    }
}

pub(crate) fn draw_vitals_tab(st: &MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let batt = st.vitals.battery_pct.map_or("AC / Unknown".to_string(), |p| format!("{p}%{}", if st.vitals.charging { " (Charging)" } else { "" }));
    c.text(&format!("Battery: {batt}"), RectF { x: b.x + 18.0, y: b.y + 24.0, w: b.w - 36.0, h: 24.0 }, &TextStyle { size: 14.0, color: TEXT, align: Align::Left });
    c.text(&format!("Memory: {:.1} / {:.1} GB", st.vitals.mem_used_gb, st.vitals.mem_total_gb), RectF { x: b.x + 18.0, y: b.y + 58.0, w: b.w - 36.0, h: 24.0 }, &TextStyle { size: 14.0, color: SUBTEXT, align: Align::Left });
}

pub(crate) fn draw_controls_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let pct = (st.volume * 100.0).round() as u8;
    c.text(&format!("Output Volume: {pct}%{}", if st.muted { " (Muted)" } else { "" }), RectF { x: b.x + 18.0, y: b.y + 20.0, w: b.w - 36.0, h: 24.0 }, &TextStyle { size: 14.0, color: TEXT, align: Align::Left });
    let mut x = b.x + 18.0;
    for (lbl, act) in [("-10%", MacAction::VolDown), (if st.muted { "Unmute" } else { "Mute" }, MacAction::ToggleMute), ("+10%", MacAction::VolUp)] {
        let r = RectF { x, y: b.y + 62.0, w: 84.0, h: 32.0 };
        c.round_rect(r, 16.0, Rgba(0xFF, 0xFF, 0xFF, 0x1E));
        c.text(lbl, r, &TextStyle { size: 12.5, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: r, action: act });
        x += 94.0;
    }
}

pub(crate) fn draw_todo_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    for (i, item) in st.todos.iter().enumerate() {
        let r = RectF { x: b.x + 14.0, y: b.y + 14.0 + i as f32 * 40.0, w: b.w - 28.0, h: 34.0 };
        c.round_rect(r, 10.0, Rgba(0xFF, 0xFF, 0xFF, if item.done { 0x0A } else { 0x16 }));
        let prefix = if item.done { "✓ " } else { "○ " };
        c.text(&format!("{prefix}{}", item.title), RectF { x: r.x + 12.0, w: r.w - 24.0, ..r }, &TextStyle { size: 13.0, color: if item.done { SUBTEXT } else { TEXT }, align: Align::Left });
        st.hits.push(MacHit { rect: r, action: MacAction::ToggleTodo(i) });
    }
}
