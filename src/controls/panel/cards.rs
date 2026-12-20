//! Left-column cards: volume, brightness, sound output picker, per-app mixer, and footer.

use super::super::service::ControlsState;
use super::{ControlsPanel, CtlAction, Slider};
use crate::config::{Rgba, Theme};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

pub(super) const GAP: f32 = 8.0;
pub(super) const CARD_ICON: f32 = 26.0;
const CARD_GLYPH: f32 = 12.0;
pub(super) const CARD_PAD: f32 = 8.0;
const ROW_GAP: f32 = 5.0;
const BAR_H: f32 = 16.0;
const CHIP_H: f32 = 24.0;
pub(super) const VOLUME_CARD_H: f32 = CARD_PAD + CARD_ICON + ROW_GAP + BAR_H + ROW_GAP + CHIP_H + CARD_PAD;
pub(super) const BRIGHTNESS_BODY_H: f32 = CARD_ICON + ROW_GAP + BAR_H;
const CARD_RADIUS: f32 = 14.0;
pub(super) const FOOT_H: f32 = 22.0;
const ROW_H: f32 = 28.0;
pub(super) const OUTPUT_ROW_H: f32 = 25.0;
pub(super) const OUTPUT_GAP: f32 = 2.0;
pub(super) const APP_ROW_H: f32 = 38.0;
const APPS_BTN: f32 = 66.0;
pub(super) const WHEEL_STEP: f32 = 42.0;
pub(super) const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
pub(super) const ON_ICON: Rgba = Rgba(0x10, 0x10, 0x12, 0xFF);
pub(super) const GLYPH_MUTE: char = '\u{E74F}';
pub(super) const GLYPH_VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
const GLYPH_SUN: char = '\u{E706}';
const GLYPH_SWITCH: char = '\u{E8AB}';
const SCREEN_CHIP_W: f32 = 96.0;
const SCREEN_CHIP_H: f32 = 22.0;
const GLYPH_SPEAKERS: char = '\u{E7F5}';
pub(super) const GLYPH_CHEVRON: char = '\u{E76C}';
pub(super) const GLYPH_BACK: char = '\u{E72B}';
const GLYPH_APPS: char = '\u{E71D}';
pub(super) const GLYPH_CHECK: char = '\u{E73E}';
const GLYPH_GEAR: char = '\u{E713}';
pub(super) const GLYPH_BATTERY_FULL: char = '\u{E83F}';
pub(super) const GLYPH_BATTERY_0: u32 = 0xE850;
pub(super) const GLYPH_CHARGING_0: u32 = 0xE85A;
const GLYPH_CHARGING_9: char = '\u{E83E}';
const GLYPH_CHARGING_FULL: char = '\u{EA93}';
pub(super) const CHARGING: Rgba = Rgba(0x34, 0xC7, 0x59, 0xFF);
pub(super) const CHARGING_ON_LIGHT: Rgba = Rgba(0x24, 0x8A, 0x3D, 0xFF);

pub(super) fn fade(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as i32)
}

pub fn volume_glyph(level: f32, muted: bool) -> char {
    if muted || level <= 0.0 {
        return GLYPH_MUTE;
    }
    GLYPH_VOLUME[((level * 3.0).ceil() as usize).min(3)]
}

pub fn battery_glyph(pct: u8, charging: bool) -> char {
    let tenth = ((f32::from(pct) / 10.0).round() as u32).min(10);
    let pick = |base: u32| char::from_u32(base + tenth).unwrap_or(GLYPH_BATTERY_FULL);
    match (charging, tenth) {
        (false, 10) => GLYPH_BATTERY_FULL,
        (false, _) => pick(GLYPH_BATTERY_0),
        (true, 10) => GLYPH_CHARGING_FULL,
        (true, 9) => GLYPH_CHARGING_9,
        (true, _) => pick(GLYPH_CHARGING_0),
    }
}

/// The battery icon's colour: green while it charges, else the text's.
pub fn battery_color(charging: bool, theme: &Theme) -> Rgba {
    let Rgba(r, g, b, _) = theme.text;
    let on_light = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b) < 128.0;
    match (charging, on_light) {
        (false, _) => theme.text,
        (true, false) => CHARGING,
        (true, true) => CHARGING_ON_LIGHT,
    }
}

fn card(p: &mut Painter, r: RectF) {
    let c = p.theme.text;
    p.round_rect(r, CARD_RADIUS, fade(c, 0x12));
}

fn clip_hits(hits: &mut Vec<HitRegion>, from: usize, view: RectF) {
    let tail: Vec<HitRegion> = hits.split_off(from);
    hits.extend(tail.into_iter().filter_map(|mut h| {
        let top = h.rect.y.max(view.y);
        let bot = (h.rect.y + h.rect.h).min(view.y + view.h);
        (bot - top >= 6.0).then(|| {
            h.rect.y = top;
            h.rect.h = bot - top;
            h
        })
    }));
}

fn screen_chip(card: RectF, icon: RectF) -> RectF {
    RectF { x: card.x + card.w - CARD_PAD - SCREEN_CHIP_W, y: icon.y + (icon.h - SCREEN_CHIP_H) / 2.0, w: SCREEN_CHIP_W, h: SCREEN_CHIP_H }
}

pub(super) fn screen_name(s: crate::controls::display::Screen) -> String {
    use crate::controls::display::Screen;
    match s {
        Screen::BuiltIn => tr("Built-in screen").into(),
        Screen::External(i) => trf("Screen {}", &[&(i + 1)]),
    }
}

pub(super) fn left_cards(left: RectF) -> (RectF, RectF) {
    let vol_h = VOLUME_CARD_H.min((left.h * 0.6).floor());
    (RectF { h: vol_h, ..left }, RectF { y: left.y + vol_h + GAP, h: left.h - vol_h - GAP, ..left })
}

fn heading(p: &mut Painter, card: RectF, icon: RectF, label: &str, value: Option<&str>) {
    let theme = p.theme.clone();
    let row = RectF { x: icon.x + icon.w + 8.0, w: card.x + card.w - icon.x - icon.w - 22.0, ..icon };
    let t = TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() };
    p.text(label, row, &t);
    if let Some(v) = value {
        let s = TextStyle { size: 12.0, color: theme.subtext, align: Align::Right, mono: true, ..TextStyle::default() };
        p.text(v, row, &s);
    }
}

fn draw_slider(p: &mut Painter, bar: RectF, value: f32, live: bool, which: Slider, enabled: bool, hits: &mut Vec<HitRegion>) {
    let c = if live { p.theme.accent } else { p.theme.subtext };
    p.slider(bar, value, c);
    if enabled {
        let grab = RectF { y: bar.y - 6.0, h: bar.h + 12.0, ..bar };
        hits.push(HitRegion { rect: grab, action: Action::Ctl(CtlAction::Slider(which)), drag: true });
    }
}

pub(super) fn app_row_rects(body: RectF, y: f32) -> (RectF, RectF) {
    let mute = RectF { x: body.x, y: y + 15.0, w: 20.0, h: 20.0 };
    let bar = RectF { x: body.x + 24.0, y: y + 17.0, w: (body.w - 24.0).max(0.0), h: 16.0 };
    (mute, bar)
}

impl ControlsPanel {
    pub(super) fn draw_volume(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let (level, muted) = st.volume.unwrap_or((0.0, false));
        let has = st.volume.is_some();
        let btn = RectF { x: r.x + CARD_PAD, y: r.y + CARD_PAD, w: CARD_ICON, h: CARD_ICON };
        let (bg, fg) = if muted { (fade(DANGER, 0x38), DANGER) } else { (fade(theme.text, 0x18), theme.text) };
        p.round_rect(btn, CARD_ICON / 2.0, bg);
        p.icon(volume_glyph(level, muted), btn, CARD_GLYPH, fg);
        if has {
            hits.push(HitRegion { rect: btn, action: Action::Ctl(CtlAction::SpeakerMute), drag: false });
        }
        heading(p, r, btn, tr("Volume"), has.then(|| percent(level)).as_deref());
        let bar = RectF { x: r.x + 14.0, y: btn.y + btn.h + ROW_GAP, w: r.w - 28.0, h: BAR_H };
        draw_slider(p, bar, level, has && !muted, Slider::Volume, has, hits);
        let chip = RectF { x: r.x + CARD_PAD, y: bar.y + bar.h + ROW_GAP, w: r.w - 2.0 * CARD_PAD - APPS_BTN - 6.0, h: CHIP_H };
        if chip.y + chip.h > r.y + r.h {
            return;
        }
        let apps = RectF { x: chip.x + chip.w + 6.0, w: APPS_BTN, ..chip };
        let mix = if st.apps.is_empty() { tr("Mixer").to_string() } else { format!("{} ({})", tr("Mixer"), st.apps.len()) };
        p.round_rect(apps, 12.0, if st.apps.is_empty() { fade(theme.text, 0x10) } else { fade(theme.accent, 0x26) });
        p.icon(GLYPH_APPS, RectF { x: apps.x + 6.0, w: 14.0, ..apps }, 10.5, if st.apps.is_empty() { theme.subtext } else { theme.accent });
        p.text(&mix, RectF { x: apps.x + 20.0, w: apps.w - 24.0, ..apps }, &TextStyle { size: 10.5, weight: 600, color: if st.apps.is_empty() { theme.subtext } else { theme.text }, ..TextStyle::default() });
        hits.push(HitRegion { rect: apps, action: Action::Ctl(CtlAction::ShowApps), drag: false });
        let name = st.outputs.iter().find(|o| o.default).map_or(tr("No output device"), |o| o.name.as_str());
        p.round_rect(chip, 12.0, fade(theme.text, 0x10));
        p.icon(GLYPH_SPEAKERS, RectF { w: 26.0, ..chip }, 11.0, theme.subtext);
        let t = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
        p.text(name, RectF { x: chip.x + 26.0, w: chip.w - 50.0, ..chip }, &t);
        if st.outputs.len() > 1 {
            p.icon(GLYPH_CHEVRON, RectF { x: chip.x + chip.w - 24.0, w: 20.0, ..chip }, 9.0, theme.subtext);
            hits.push(HitRegion { rect: chip, action: Action::Ctl(CtlAction::ShowOutputs), drag: false });
        }
    }

    pub(super) fn draw_brightness(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let has = st.brightness.is_some();
        let level = st.brightness.unwrap_or(0.0);
        let top = r.y + ((r.h - BRIGHTNESS_BODY_H) / 2.0).max(CARD_PAD).floor();
        let ico = RectF { x: r.x + CARD_PAD, y: top, w: CARD_ICON, h: CARD_ICON };
        p.round_rect(ico, CARD_ICON / 2.0, fade(theme.text, 0x18));
        p.icon(GLYPH_SUN, ico, CARD_GLYPH, if has { theme.text } else { theme.subtext });
        match st.screen.filter(|_| st.screens > 1) {
            Some(screen) => {
                heading(p, r, ico, tr("Brightness"), None);
                let chip = screen_chip(r, ico);
                p.round_rect(chip, SCREEN_CHIP_H / 2.0, fade(theme.text, 0x10));
                let t = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
                p.text(&screen_name(screen), RectF { x: chip.x + 9.0, w: chip.w - 30.0, ..chip }, &t);
                p.icon(GLYPH_SWITCH, RectF { x: chip.x + chip.w - 22.0, w: 16.0, ..chip }, 10.0, theme.subtext);
                hits.push(HitRegion { rect: chip, action: Action::Ctl(CtlAction::SwitchScreen), drag: false });
            }
            None => heading(p, r, ico, tr("Brightness"), has.then(|| percent(level)).as_deref()),
        }
        let bar = RectF { x: r.x + 14.0, y: ico.y + ico.h + ROW_GAP, w: r.w - 28.0, h: BAR_H };
        if has {
            draw_slider(p, bar, level, true, Slider::Brightness, true, hits);
        } else {
            let t = TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() };
            p.text(tr("Not adjustable on this screen"), bar, &t);
        }
    }

    pub(super) fn draw_outputs(&mut self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let head = RectF { x: r.x + 8.0, y: r.y + 5.0, w: r.w - 16.0, h: 24.0 };
        p.icon(GLYPH_BACK, RectF { w: 24.0, ..head }, 11.0, theme.text);
        p.text(tr("Sound output"), RectF { x: head.x + 28.0, w: head.w - 28.0, ..head }, &TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() });
        hits.push(HitRegion { rect: head, action: Action::Ctl(CtlAction::ShowOutputs), drag: false });
        let list_y = head.y + head.h + 3.0;
        let list = RectF { x: r.x + 6.0, y: list_y, w: r.w - 12.0, h: (r.y + r.h - 4.0 - list_y).max(0.0) };
        let step = OUTPUT_ROW_H + OUTPUT_GAP;
        let total = if st.outputs.is_empty() { 0.0 } else { st.outputs.len() as f32 * step - OUTPUT_GAP };
        self.outputs_scroll = self.outputs_scroll.clamp(0.0, (total - list.h).max(0.0));
        crate::ui::scroll::report(list, self.outputs_scroll, total, false, WHEEL_STEP);
        let first_hit = hits.len();
        p.push_clip(list);
        let mut y = list.y - self.outputs_scroll;
        for (i, o) in st.outputs.iter().enumerate() {
            let row = RectF { x: list.x, y, w: list.w, h: OUTPUT_ROW_H };
            if row.y + row.h >= list.y && row.y <= list.y + list.h {
                if o.default {
                    p.round_rect(row, 9.0, fade(theme.accent, 0x30));
                }
                let s = TextStyle { size: 12.0, weight: if o.default { 600 } else { 400 }, color: theme.text, ..TextStyle::default() };
                p.text(&o.name, RectF { x: row.x + 10.0, w: row.w - 38.0, ..row }, &s);
                if o.default {
                    p.icon(GLYPH_CHECK, RectF { x: row.x + row.w - 28.0, w: 24.0, ..row }, 11.0, theme.accent);
                }
                hits.push(HitRegion { rect: row, action: Action::Ctl(CtlAction::PickOutput(i)), drag: false });
            }
            y += step;
        }
        p.pop_clip();
        clip_hits(hits, first_hit, list);
    }

    pub(super) fn draw_apps(&mut self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        card(p, r);
        let head = RectF { x: r.x + 8.0, y: r.y + 6.0, w: r.w - 16.0, h: 26.0 };
        p.icon(GLYPH_BACK, RectF { w: 24.0, ..head }, 11.0, theme.text);
        p.text(tr("Volume per app"), RectF { x: head.x + 28.0, w: head.w - 28.0, ..head }, &TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() });
        hits.push(HitRegion { rect: head, action: Action::Ctl(CtlAction::ShowApps), drag: false });
        let body = RectF { x: r.x + 14.0, y: head.y + head.h + 4.0, w: r.w - 28.0, h: (r.h - head.h - 14.0).max(0.0) };
        if st.apps.is_empty() {
            return p.text(tr("No app is playing sound"), RectF { h: ROW_H, ..body }, &TextStyle { size: 11.5, color: theme.subtext, ..TextStyle::default() });
        }
        let total = st.apps.len() as f32 * APP_ROW_H;
        self.apps_scroll = self.apps_scroll.clamp(0.0, (total - body.h).max(0.0));
        crate::ui::scroll::report(RectF { x: r.x + 4.0, w: r.w - 8.0, ..body }, self.apps_scroll, total, false, WHEEL_STEP);
        let name = TextStyle { size: 11.5, color: theme.text, ..TextStyle::default() };
        let first_hit = hits.len();
        p.push_clip(RectF { x: r.x + 4.0, w: r.w - 8.0, ..body });
        let mut y = body.y - self.apps_scroll;
        for (i, a) in st.apps.iter().enumerate() {
            if y + APP_ROW_H >= body.y && y <= body.y + body.h {
                p.text(&a.name, RectF { x: body.x, y, w: body.w - 42.0, h: 16.0 }, &name);
                p.text(&percent(a.level), RectF { x: body.x + body.w - 40.0, y, w: 40.0, h: 16.0 }, &TextStyle { size: 10.5, color: theme.subtext, align: Align::Right, mono: true, ..TextStyle::default() });
                let (mute, bar) = app_row_rects(body, y);
                p.icon(volume_glyph(a.level, a.muted), mute, 12.0, if a.muted { theme.subtext } else { theme.text });
                hits.push(HitRegion { rect: mute, action: Action::Ctl(CtlAction::AppMute(i)), drag: false });
                draw_slider(p, bar, a.level, !a.muted, Slider::App(i), true, hits);
            }
            y += APP_ROW_H;
        }
        p.pop_clip();
        clip_hits(hits, first_hit, body);
    }

    pub(super) fn draw_footer(&self, p: &mut Painter, r: RectF, st: &ControlsState, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let mut x = r.x + 4.0;
        if let Some((pct, charging)) = st.battery {
            p.icon(battery_glyph(pct, charging), RectF { x, w: 22.0, ..r }, 13.0, battery_color(charging, &theme));
            p.text(&format!("{pct}%"), RectF { x: x + 26.0, w: 44.0, ..r }, &TextStyle { size: 12.0, weight: 600, color: theme.text, mono: true, ..TextStyle::default() });
            x += 74.0;
        }
        if let Some(e) = &st.error {
            p.text(tr(e), RectF { x, w: r.x + r.w - x - 30.0, ..r }, &TextStyle { size: 11.0, color: DANGER, ..TextStyle::default() });
        } else if let Some(s) = self.privacy.summary() { super::tiles::draw_privacy_chip(p, RectF { x, w: (r.x + r.w - x - 30.0).max(0.0), ..r }, &s, &self.privacy, hits); }
        let gear = RectF { x: r.x + r.w - 26.0, w: 26.0, ..r }; p.icon(GLYPH_GEAR, gear, 13.0, theme.subtext);
        hits.push(HitRegion { rect: gear, action: Action::Ctl(CtlAction::Settings), drag: false });
    }
}
