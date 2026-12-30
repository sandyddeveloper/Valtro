//! Rendering helpers for macOS Notes/Sticky, Markets, Radios/Weather, and Ambient Soundscapes.

use valtro_core::color::Rgba;
use valtro_core::geometry::RectF;
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::ambient::Soundscape;
use crate::ui::{ACCENT, CARD, GREEN, MacAction, MacHit, MacIslandState, SUBTEXT, TEXT};

pub(crate) fn draw_notes_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    c.text("Notes (click Pin for desktop sticky)", RectF { x: b.x + 14.0, y: b.y + 10.0, w: b.w - 28.0, h: 22.0 }, &TextStyle { size: 12.5, color: SUBTEXT, align: Align::Left });
    for (i, n) in st.notes.iter().take(4).enumerate() {
        let r = RectF { x: b.x + 12.0, y: b.y + 38.0 + i as f32 * 38.0, w: b.w - 24.0, h: 32.0 };
        c.round_rect(r, 9.0, Rgba(0xFF, 0xFF, 0xFF, 0x12));
        c.text(&format!("{} — {}", n.title, n.body), RectF { x: r.x + 10.0, w: r.w - 76.0, ..r }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
        let pin_r = RectF { x: r.x + r.w - 58.0, y: r.y + 4.0, w: 50.0, h: 24.0 };
        c.round_rect(pin_r, 12.0, if n.pinned { ACCENT } else { Rgba(0xFF, 0xFF, 0xFF, 0x1E) });
        c.text(if n.pinned { "Pinned" } else { "Pin" }, pin_r, &TextStyle { size: 11.0, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: pin_r, action: MacAction::TogglePinNote(i) });
    }
}

pub(crate) fn draw_markets_tab(st: &MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    c.text("Live Markets", RectF { x: b.x + 14.0, y: b.y + 10.0, w: b.w - 28.0, h: 22.0 }, &TextStyle { size: 12.5, color: SUBTEXT, align: Align::Left });
    if st.quotes.is_empty() {
        c.text("Fetching Gold, Silver, Sensex, Nifty 50, USD/INR...", RectF { x: b.x + 14.0, y: b.y + 60.0, w: b.w - 28.0, h: 24.0 }, &TextStyle { size: 12.5, color: SUBTEXT, align: Align::Center });
        return;
    }
    for (i, q) in st.quotes.iter().take(5).enumerate() {
        let r = RectF { x: b.x + 12.0, y: b.y + 36.0 + i as f32 * 31.0, w: b.w - 24.0, h: 26.0 };
        c.round_rect(r, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0x10));
        c.text(&q.label, RectF { x: r.x + 10.0, w: 120.0, ..r }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
        c.text(&q.price, RectF { x: r.x + r.w - 170.0, w: 90.0, ..r }, &TextStyle { size: 12.0, color: TEXT, align: Align::Right });
        let chg_col = if q.change_pct >= 0.0 { GREEN } else { Rgba(0xFF, 0x45, 0x3A, 0xFF) };
        c.text(&format!("{:+.2}%", q.change_pct), RectF { x: r.x + r.w - 74.0, w: 64.0, ..r }, &TextStyle { size: 11.5, color: chg_col, align: Align::Right });
    }
}

pub(crate) fn draw_radios_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let wx = st.weather.as_ref().map_or("Weather: --".into(), |w| format!("{}: {:.1}°C · {}", w.place, w.temp_c, w.condition));
    c.text(&wx, RectF { x: b.x + 14.0, y: b.y + 12.0, w: b.w - 28.0, h: 22.0 }, &TextStyle { size: 13.0, color: ACCENT, align: Align::Left });
    c.text(&format!("Wi-Fi: {}", st.radios.wifi_ssid), RectF { x: b.x + 14.0, y: b.y + 38.0, w: b.w - 28.0, h: 20.0 }, &TextStyle { size: 12.5, color: TEXT, align: Align::Left });

    let mut y = b.y + 66.0;
    for bt in st.radios.bluetooth.iter().take(2) {
        let batt = bt.battery.map_or(String::new(), |p| format!(" · {p}%"));
        c.text(&format!("BT: {}{batt}", bt.name), RectF { x: b.x + 14.0, y, w: b.w - 28.0, h: 20.0 }, &TextStyle { size: 12.0, color: SUBTEXT, align: Align::Left });
        y += 22.0;
    }

    let mut x = b.x + 14.0;
    for (lbl, kind) in [("Rain", Soundscape::Rain), ("Brown", Soundscape::BrownNoise), ("Mute Amb", Soundscape::Off)] {
        let lit = st.ambient.soundscape == kind && kind != Soundscape::Off;
        let r = RectF { x, y: b.y + 124.0, w: 86.0, h: 28.0 };
        c.round_rect(r, 14.0, if lit { GREEN } else { Rgba(0xFF, 0xFF, 0xFF, 0x1A) });
        c.text(lbl, r, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: r, action: MacAction::SetSoundscape(kind) });
        x += 94.0;
    }
    let eye_r = RectF { x: b.x + b.w - 150.0, y: b.y + 124.0, w: 136.0, h: 28.0 };
    c.round_rect(eye_r, 14.0, Rgba(0xFF, 0xFF, 0xFF, 0x16));
    c.text(&format!("Eye Care {}", st.ambient.eyecare_label()), eye_r, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
    st.hits.push(MacHit { rect: eye_r, action: MacAction::ToggleEyeCare });

    let wall_r = RectF { x: b.x + 14.0, y: b.y + 160.0, w: 160.0, h: 26.0 };
    c.round_rect(wall_r, 13.0, Rgba(0xFF, 0xFF, 0xFF, 0x18));
    c.text("Refresh 4K Wallpaper", wall_r, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
    st.hits.push(MacHit { rect: wall_r, action: MacAction::NextWallpaper });
}
