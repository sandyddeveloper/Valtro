//! Drawing individual dock items: app buttons, badges, pills, logo,
//! network, microphone, battery, language, speed, and clock.

use super::draw::Look;
use super::types::{
    ACTIVE_ALPHA, BADGE_COLOR, BADGE_H, BADGE_OVER, BADGE_TEXT, BATTERY_GAP, BATTERY_ICON, FLASH_ALPHA, GLYPH_APP, GLYPH_MIC, GLYPH_MIC_OFF,
    GLYPH_WIFI, GLYPH_WIFI_1, GLYPH_WIFI_2, GLYPH_WIFI_3, GLYPH_WIRED, HIGHLIGHT, HIGHLIGHT_APART, HIGHLIGHT_EDGE, ICON, ICON_ROOM,
    LINE_H, LOGO, LOGO_GAP, MIC_ICON, MUTED, Mic, Net, PILL_ACTIVE, PILL_RUNNING, PILL_THICK, SPEED_GAP, SPEED_TEXT, TEXT_SIZE, TaskCell, WIDE_INSET,
    ZOOM_MIN, centred,
};
use crate::config::{BarStyle, Rgba, StartLogo, Theme};
use crate::controls::panel::{battery_color, battery_glyph};
use crate::layout::RectF;
use crate::taskbar::geometry::Side;
use crate::taskbar::layout::TRAY_W;
use crate::ui::painter::{Align, Painter, TextStyle};

/// One app's button: its background when in front or flashing, its icon
/// (or a plain app glyph), and the running pill.
pub(super) fn task(p: &mut Painter, cell: RectF, t: &TaskCell, accent: Rgba, look: &Look) {
    let (theme, side) = (look.theme, look.side);
    let spec = look.style.spec();
    let zoom = look.zoom(cell);
    let icon_k = spec.icon / ICON;
    let back = if t.flashing {
        Some(Rgba(accent.0, accent.1, accent.2, FLASH_ALPHA))
    } else if t.active && !spec.dot_only {
        Some(Rgba(theme.text.0, theme.text.1, theme.text.2, ACTIVE_ALPHA))
    } else {
        None
    };
    if let Some(c) = back {
        let box_r = highlight_rect(cell, side, zoom * icon_k);
        let rad = spec.highlight_r * zoom;
        p.round_rect(box_r, rad, c);
        if look.style == BarStyle::Capsules && t.active && !t.flashing {
            p.round_rect_stroke(box_r, rad, look.hair, Rgba(accent.0, accent.1, accent.2, 0x48));
        }
    }
    let icon = centred(cell, spec.icon * zoom);
    match (&t.icon, &t.large) {
        (_, Some(large)) if zoom * icon_k >= ZOOM_MIN => p.scaled_image(large, icon),
        (Some(bmp), _) => p.crisp_image(bmp, icon),
        (None, _) => p.icon(GLYPH_APP, icon, spec.icon * 0.8 * zoom, theme.subtext),
    }
    if let Some(n) = &t.badge {
        let st = TextStyle { size: BADGE_TEXT, weight: 700, color: Rgba(0xFF, 0xFF, 0xFF, 0xFF), align: Align::Center, ..TextStyle::default() };
        let r = badge_rect(icon, p.text_width(n, &st));
        p.round_rect(r, BADGE_H / 2.0, BADGE_COLOR);
        p.text(n, r, &st);
    }
    if t.running {
        let c = if t.active { accent } else { theme.subtext };
        if spec.dot_only {
            draw_dot(p, cell, side, t.active, c);
        } else {
            let pill = pill_rect(cell, side, t.active, zoom * icon_k);
            p.round_rect(pill, PILL_THICK / 2.0, c);
        }
    }
}

fn draw_dot(p: &mut Painter, cell: RectF, side: Side, active: bool, c: Rgba) {
    let radius = if active { 2.25 } else { 1.75 };
    let (cx, cy) = match side {
        Side::Bottom => (cell.x + cell.w / 2.0, cell.y + cell.h - 4.0),
        Side::Top => (cell.x + cell.w / 2.0, cell.y + 4.0),
        Side::Left => (cell.x + 4.0, cell.y + cell.h / 2.0),
        Side::Right => (cell.x + cell.w - 4.0, cell.y + cell.h / 2.0),
    };
    p.circle(cx, cy, radius, c);
}

/// A badge with text `w` wide, on the top right corner of `icon`.
fn badge_rect(icon: RectF, w: f32) -> RectF {
    let w = (w + 6.0).max(BADGE_H);
    RectF { x: icon.x + icon.w + BADGE_OVER - w, y: icon.y - BADGE_OVER, w, h: BADGE_H }
}

/// The square behind an icon (hovered, or its app in front): centred on it,
/// with room for the running pill beside it. It grows with its icon.
pub(super) fn highlight_rect(cell: RectF, side: Side, zoom: f32) -> RectF {
    let (across, along) = if side.is_vertical() { (cell.w, cell.h) } else { (cell.h, cell.w) };
    let size = HIGHLIGHT.min(along - HIGHLIGHT_APART) * zoom;
    centred(cell, size.min(across - 2.0 * HIGHLIGHT_EDGE))
}

/// The highlight of a part that is longer than its neighbours: nearly the
/// cell's whole length, but only `thick` across, however much the dock swells.
pub(super) fn wide_highlight(cell: RectF, side: Side, thick: f32) -> RectF {
    if side.is_vertical() {
        RectF { x: cell.x + (cell.w - thick) / 2.0, y: cell.y + WIDE_INSET, w: thick, h: cell.h - 2.0 * WIDE_INSET }
    } else {
        RectF { x: cell.x + WIDE_INSET, y: cell.y + (cell.h - thick) / 2.0, w: cell.w - 2.0 * WIDE_INSET, h: thick }
    }
}

/// A tray button follows the full dock height, with equal margins above
/// and below. Preserve its width and the gaps between neighbouring buttons.
pub(super) fn tray_highlight(cell: RectF, side: Side) -> RectF {
    let (along, across) = if side.is_vertical() { (cell.h, cell.w) } else { (cell.w, cell.h) };
    let size = (across - 2.0 * HIGHLIGHT_EDGE).max(2.0 * LINE_H + 2.0).min(across);
    if along > TRAY_W {
        return wide_highlight(cell, side, size);
    }
    let width = along - HIGHLIGHT_APART;
    let (w, h) = if side.is_vertical() { (size, width) } else { (width, size) };
    RectF { x: cell.x + (cell.w - w) / 2.0, y: cell.y + (cell.h - h) / 2.0, w, h }
}

/// The battery's icon and the start of its percentage, centred together.
pub(super) fn battery_spots(cell: RectF, text_w: f32) -> (RectF, f32) {
    let x = cell.x + (cell.w - BATTERY_ICON - BATTERY_GAP - text_w) / 2.0;
    (RectF { x, w: BATTERY_ICON, ..cell }, x + BATTERY_ICON + BATTERY_GAP)
}

/// The network icon (if it shows) and the start of its speed, centred
/// together.
pub(super) fn speed_spots(cell: RectF, icon: bool, text_w: f32) -> (RectF, f32) {
    let icon_w = if icon { MIC_ICON + SPEED_GAP } else { 0.0 };
    let x = cell.x + (cell.w - icon_w - text_w) / 2.0;
    (RectF { x, w: MIC_ICON, ..cell }, x + icon_w)
}

/// The icon size chosen, made smaller where the dock is too thin for it:
/// the grown icon keeps a little space inside its highlight.
pub(super) fn icon_scale(chosen: f32, thick: f32) -> f32 {
    icon_scale_for(chosen, thick, BarStyle::Win11)
}

pub(super) fn icon_scale_for(chosen: f32, thick: f32, style: BarStyle) -> f32 {
    let base = style.spec().icon;
    let room = (thick - 2.0 * HIGHLIGHT_EDGE - ICON_ROOM) / base;
    chosen.min(room).max(1.0)
}

/// The running pill: centred along the cell, midway between the screen-edge
/// side and the highlight; longer for the app in front.
pub(super) fn pill_rect(cell: RectF, side: Side, active: bool, zoom: f32) -> RectF {
    let len = if active { PILL_ACTIVE } else { PILL_RUNNING };
    let across = if side.is_vertical() { cell.w } else { cell.h };
    let inset = ((across - highlight_rect(cell, side, zoom).w) / 2.0 - PILL_THICK) / 2.0;
    if side.is_vertical() {
        let x = if side == Side::Left { cell.x + inset } else { cell.x + cell.w - inset - PILL_THICK };
        RectF { x, y: cell.y + (cell.h - len) / 2.0, w: PILL_THICK, h: len }
    } else {
        let y = if side == Side::Top { cell.y + inset } else { cell.y + cell.h - inset - PILL_THICK };
        RectF { x: cell.x + (cell.w - len) / 2.0, y, w: len, h: PILL_THICK }
    }
}

/// The Start squares' colours: top left, top right, bottom left, bottom right.
pub(super) fn logo_colours(logo: StartLogo, accent: Rgba) -> [Rgba; 4] {
    match logo {
        StartLogo::Accent => [accent; 4],
        StartLogo::Windows => [Rgba(0x4C, 0xC2, 0xFF, 0xFF), Rgba(0x2B, 0xA4, 0xF5, 0xFF), Rgba(0x1A, 0x92, 0xEC, 0xFF), Rgba(0x00, 0x78, 0xD4, 0xFF)],
    }
}

/// Four squares, centred in the Start cell.
pub(super) fn windows_logo(p: &mut Painter, cell: RectF, colours: [Rgba; 4], zoom: f32) {
    let size = LOGO * zoom;
    let sq = (size - LOGO_GAP) / 2.0;
    let x0 = cell.x + (cell.w - size) / 2.0;
    let y0 = cell.y + (cell.h - size) / 2.0;
    for ((dx, dy), c) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].into_iter().zip(colours) {
        let r = RectF { x: x0 + dx * (sq + LOGO_GAP), y: y0 + dy * (sq + LOGO_GAP), w: sq, h: sq };
        p.round_rect(r, 1.5, c);
    }
}

/// Crisp 3x3 rounded app-drawer grid centred in the Apps cell.
pub(super) fn apps_icon(p: &mut Painter, cell: RectF, color: Rgba, zoom: f32) {
    let size = LOGO * zoom;
    let gap = 2.0 * zoom;
    let tile = (size - 2.0 * gap) / 3.0;
    let x0 = cell.x + (cell.w - size) / 2.0;
    let y0 = cell.y + (cell.h - size) / 2.0;
    let rad = (tile * 0.32).max(1.0);
    for dy in 0..3 {
        for dx in 0..3 {
            let r = RectF { x: x0 + dx as f32 * (tile + gap), y: y0 + dy as f32 * (tile + gap), w: tile, h: tile };
            p.round_rect(r, rad, color);
        }
    }
}

/// Crisp dual-pane split icon for Workspaces & Window Snap Presets, with an optional active desktop pill.
pub(super) fn workspaces_icon(p: &mut Painter, cell: RectF, accent: Rgba, color: Rgba, zoom: f32, (cur, total): (usize, usize)) {
    let w = (LOGO + 2.0) * zoom;
    let h = LOGO * 0.85 * zoom;
    let x0 = cell.x + (cell.w - w) / 2.0;
    let y0 = cell.y + (cell.h - h) / 2.0;
    let gap = 2.0 * zoom;
    let lw = (w - gap) * 0.54;
    let rw = w - gap - lw;
    let hh = (h - gap) / 2.0;
    p.round_rect(RectF { x: x0, y: y0, w: lw, h }, 2.0 * zoom, color);
    p.round_rect(RectF { x: x0 + lw + gap, y: y0, w: rw, h: hh }, 1.6 * zoom, accent);
    p.round_rect(RectF { x: x0 + lw + gap, y: y0 + hh + gap, w: rw, h: hh }, 1.6 * zoom, Rgba(color.0, color.1, color.2, 0xB0));
    if total > 1 {
        let br = RectF { x: x0 + w - 8.5, y: y0 + h - 8.5, w: 11.0, h: 11.0 };
        p.round_rect(br, 5.5, accent);
        let st = TextStyle { size: 7.5, weight: 700, color: Rgba(0x10, 0x10, 0x12, 0xFF), align: Align::Center, ..TextStyle::default() };
        p.text(&cur.min(9).to_string(), br, &st);
    }
}

/// Wi-Fi by its bars, a cable when wired, a faint Wi-Fi when offline.
pub(super) fn net_look(n: Net, theme: &Theme) -> (char, Rgba) {
    match n {
        Net::Wifi(Some(0 | 1)) => (GLYPH_WIFI_1, theme.text),
        Net::Wifi(Some(2)) => (GLYPH_WIFI_2, theme.text),
        Net::Wifi(Some(3)) => (GLYPH_WIFI_3, theme.text),
        Net::Wifi(_) => (GLYPH_WIFI, theme.text),
        Net::Wired => (GLYPH_WIRED, theme.text),
        Net::Offline => (GLYPH_WIFI, theme.subtext),
    }
}

/// Red while muted, the accent while an app listens.
pub(super) fn mic_look(m: Mic, accent: Rgba, theme: &Theme) -> (char, Rgba) {
    match m {
        Mic { muted: true, .. } => (GLYPH_MIC_OFF, MUTED),
        Mic { in_use: true, .. } => (GLYPH_MIC, accent),
        _ => (GLYPH_MIC, theme.text),
    }
}

/// The battery icon (green while charging) and its percentage: side by side,
/// or the icon over the percentage on a narrow dock.
pub(super) fn battery(p: &mut Painter, cell: RectF, (pct, charging): (u8, bool), theme: &Theme, narrow: bool) {
    let (glyph, color) = (battery_glyph(pct, charging), battery_color(charging, theme));
    let label = format!("{pct}%");
    let mid = cell.y + cell.h / 2.0;
    if narrow {
        let st = TextStyle { size: TEXT_SIZE, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.icon(glyph, RectF { y: mid - LINE_H, h: LINE_H, ..cell }, BATTERY_ICON, color);
        p.text(&label, RectF { y: mid, h: LINE_H, ..cell }, &st);
    } else {
        let st = TextStyle { size: TEXT_SIZE, color: theme.text, align: Align::Left, ..TextStyle::default() };
        let (icon, x) = battery_spots(cell, p.text_width(&label, &st));
        p.icon(glyph, icon, BATTERY_ICON, color);
        p.text(&label, RectF { x, y: mid - LINE_H / 2.0, w: cell.x + cell.w - x, h: LINE_H }, &st);
    }
}

/// The language over its region, like the clock; just the language down a side.
pub(super) fn language(p: &mut Painter, cell: RectF, theme: &Theme, l: &crate::taskbar::lang::LangLabel, vertical: bool) {
    let st = TextStyle { size: TEXT_SIZE, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let mid = cell.y + cell.h / 2.0;
    if vertical || l.region.is_empty() {
        p.text(&l.lang, RectF { y: mid - LINE_H / 2.0, h: LINE_H, ..cell }, &st);
        return;
    }
    let sub = TextStyle { color: theme.subtext, ..st.clone() };
    p.text(&l.lang, RectF { y: mid - LINE_H, h: LINE_H, ..cell }, &st);
    p.text(&l.region, RectF { y: mid, h: LINE_H, ..cell }, &sub);
}

/// The network's speed down and up, beside its icon (under it down a side),
/// or alone when the icon is off.
pub(super) fn net_speed(p: &mut Painter, cell: RectF, icon: Option<(char, Rgba)>, rates: (f64, f64), theme: &Theme, vertical: bool) {
    let (down, up) = crate::taskbar::net::speed_lines(rates);
    let (spot, rest, align) = if vertical {
        let top = if icon.is_some() { TRAY_W } else { 0.0 };
        (RectF { h: TRAY_W, ..cell }, RectF { y: cell.y + top, h: cell.h - top, ..cell }, Align::Center)
    } else {
        let st = TextStyle { size: SPEED_TEXT, ..TextStyle::default() };
        let text_w = p.text_width(&down, &st).max(p.text_width(&up, &st)).ceil();
        let (spot, x) = speed_spots(cell, icon.is_some(), text_w);
        (spot, RectF { x, w: text_w + 1.0, ..cell }, Align::Left)
    };
    if let Some((glyph, color)) = icon {
        p.icon(glyph, spot, MIC_ICON, color);
    }
    let st = TextStyle { size: SPEED_TEXT, color: theme.text, align, ..TextStyle::default() };
    let (mid, line) = (rest.y + rest.h / 2.0, SPEED_TEXT + 3.0);
    p.text(&down, RectF { y: mid - line, h: line, ..rest }, &st);
    p.text(&up, RectF { y: mid, h: line, ..rest }, &TextStyle { color: theme.subtext, ..st.clone() });
}

pub(super) fn clock(p: &mut Painter, cell: RectF, theme: &Theme, (time, date): &(String, String)) {
    let st = TextStyle { size: TEXT_SIZE, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let sub = TextStyle { color: theme.subtext, ..st.clone() };
    let mid = cell.y + cell.h / 2.0;
    p.text(time, RectF { y: mid - LINE_H, h: LINE_H, ..cell }, &st);
    p.text(date, RectF { y: mid, h: LINE_H, ..cell }, &sub);
}
