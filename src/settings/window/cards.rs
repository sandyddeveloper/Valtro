//! Settings block geometry helpers and Data Folder / Updates / Theme cards.

use super::super::apps;
use super::super::calendars;
use super::super::model::{Control, Row, languages};
use super::super::sounds;
use super::super::widgets::{self, INSET, Pointer, faint};
use super::Hit;
use super::dock_styles::STYLES_H;
use super::rows::{LANG_GAP, LANG_STEP, LANG_TOP, LANG_W, ROW_DESC_H, ROW_GAP, ROW_H, SWATCH_GAP, SWATCH_STEP, SWATCH_W};
use crate::calendar::feeds;
use crate::config::{self, Config};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::painter::{Painter, TextStyle};
use crate::update::Status;

/// A row's card: its rect, a little in from the next row on each side it has one.
pub(super) fn row_card(r: RectF, first: bool, last: bool) -> RectF {
    let top = if first { 0.0 } else { ROW_GAP / 2.0 };
    let bottom = if last { 0.0 } else { ROW_GAP / 2.0 };
    RectF { y: r.y + top, h: r.h - top - bottom, ..r }
}

pub(super) fn languages_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + LANG_GAP) / (LANG_W + LANG_GAP)).max(1.0) as usize
}

fn language_height(w: f32) -> f32 {
    LANG_TOP + languages().len().div_ceil(languages_in_row(w)) as f32 * LANG_STEP - LANG_GAP + 20.0
}

pub(super) fn themes_in_row(w: f32) -> usize {
    ((w - 2.0 * INSET + SWATCH_GAP) / (SWATCH_W + SWATCH_GAP)).max(1.0) as usize
}

pub(super) fn row_height(r: &Row, w: f32, cfg: &Config) -> f32 {
    let locked = r.disabled_by(cfg).is_some();
    let base = match r.control {
        Control::DockStyles => STYLES_H,
        Control::PhoneBridge => 118.0,
        Control::WheelOrder => super::wheel_order::WHEEL_ORDER_H,
        Control::CustomShortcuts => super::shortcuts::shortcuts_height(),
        Control::SetupGuide => 94.0,
        Control::Themes => 66.0 + cfg.themes.len().div_ceil(themes_in_row(w)) as f32 * SWATCH_STEP,
        Control::AiAssistants => apps::assistants_height(cfg, w),
        Control::AiAdd => apps::add_height(cfg, w),
        Control::Player => apps::player_height(cfg, w),
        Control::Sound(_) => sounds::height(w),
        Control::Muted | Control::Skipped => 100.0,
        Control::DataFolder => 150.0,
        Control::Updates => 112.0,
        Control::Calendars => calendars::height(feeds::feeds().len()),
        Control::Language => language_height(w),
        Control::Choice { options, .. } if options.len() > 4 => {
            if w < 540.0 { 132.0 } else { 98.0 }
        }
        _ if r.desc.is_empty() && !locked => ROW_H,
        _ => ROW_DESC_H,
    };
    if locked && !r.desc.is_empty() && !r.control.is_block() { base + 16.0 } else { base }
}

/// The words of a choice's options, in the current language.
pub(super) fn labels(options: &[(&'static str, &'static str)]) -> Vec<&'static str> {
    options.iter().map(|(_, l)| tr(l)).collect()
}

pub(super) fn draw_data(p: &mut Painter, ptr: &Pointer, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
    let mono = TextStyle { size: 12.0, color: faint(0xD8), mono: true, ..TextStyle::default() };
    let dir = config::data_dir();
    p.text(&dir.to_string_lossy(), RectF { x: r.x + INSET, y: r.y + 58.0, w: r.w - 2.0 * INSET, h: 18.0 }, &mono);
    draw_buttons(p, ptr, r.x + INSET, r.y + 86.0, [(tr("Open data folder"), Hit::OpenData), (tr("Open config file"), Hit::OpenConfig)], hits);
    let ident = if crate::notifications::listener::has_package_identity() {
        tr("Notifications: set up")
    } else {
        tr("Notifications: not set up yet: see the Notifications tab")
    };
    let st = TextStyle { size: 11.5, color: faint(0x88), ..TextStyle::default() };
    p.text(ident, RectF { x: r.x + INSET, y: r.y + 124.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
}

pub(super) fn draw_phone_bridge(p: &mut Painter, ptr: &Pointer, r: RectF, cfg: &Config, hits: &mut Vec<(RectF, Hit)>) {
    let devs = crate::phone::paired_devices();
    let status = if let Some(d) = crate::phone::connected_device() {
        trf("Connected: {} ({})", &[&d.name, &d.os.label()])
    } else if devs.is_empty() {
        tr("No phones paired yet — open the Phone tab in the island to scan QR").into()
    } else {
        trf("{} paired device(s) saved", &[&devs.len()])
    };
    let _ = cfg;
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    p.text(&status, RectF { x: r.x + INSET, y: r.y + 48.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    draw_buttons(
        p,
        ptr,
        r.x + INSET,
        r.y + 74.0,
        [(tr("Bluetooth settings"), Hit::BluetoothAudio), (tr("Received folder"), Hit::OpenPhoneDownloads)],
        hits,
    );
}

pub(super) fn draw_setup_guide(p: &mut Painter, ptr: &Pointer, r: RectF, hits: &mut Vec<(RectF, Hit)>) {
    let b = widgets::button(p, ptr, r.x + INSET, r.y + 52.0, tr("Open setup guide"));
    hits.push((b, Hit::OpenSetupGuide));
}

fn draw_buttons<const N: usize>(p: &mut Painter, ptr: &Pointer, mut x: f32, y: f32, all: [(&str, Hit); N], hits: &mut Vec<(RectF, Hit)>) {
    for (label, hit) in all {
        let b = widgets::button(p, ptr, x, y, label);
        hits.push((b, hit));
        x += b.w + 10.0;
    }
}

/// Where things stand (if there is anything to say), and what the button is for.
fn update_words(s: &Status) -> (Option<String>, &'static str, Hit) {
    let check = |words: &str| ((!words.is_empty()).then(|| words.to_string()), tr("Check for updates"), Hit::CheckUpdate);
    let latest = || match crate::update::last_checked() {
        Some(hm) => format!("{} · {}", tr("This is the newest"), trf("Checked at {}", &[&hm])),
        None => tr("This is the newest").to_string(),
    };
    match s {
        Status::Unknown if crate::store::STORE => check(tr("Updates come from the Microsoft Store")),
        Status::Unknown => check(""),
        Status::Looking => check(tr("Looking…")),
        Status::Downloading { version, pct: Some(pct) } => check(&trf("Downloading {} ({}%)", &[version, pct])),
        Status::Downloading { version, pct: None } => check(&trf("Downloading {}", &[version])),
        Status::Latest => check(&latest()),
        Status::Trouble => check(tr("GitHub couldn't be reached")),
        Status::Ready(o) => (Some(trf("{} is ready", &[&o.version])), tr("Install and restart"), Hit::InstallUpdate),
    }
}

pub(super) fn draw_updates(p: &mut Painter, ptr: &Pointer, r: RectF, status: &Status, hits: &mut Vec<(RectF, Hit)>) {
    let (words, label, hit) = update_words(status);
    let st = TextStyle { size: 12.0, color: faint(0xD8), ..TextStyle::default() };
    let version = trf("Version {}", &[&env!("CARGO_PKG_VERSION")]);
    let line = match words {
        Some(w) => format!("{version} · {w}"),
        None => version,
    };
    p.text(&line, RectF { x: r.x + INSET, y: r.y + 38.0, w: r.w - 2.0 * INSET, h: 18.0 }, &st);
    if let Status::Downloading { pct, .. } = status {
        let bw = (r.w - 2.0 * INSET).max(80.0);
        let bar = RectF { x: r.x + INSET, y: r.y + 59.0, w: bw, h: 4.0 };
        p.round_rect(bar, 2.0, faint(0x28));
        let fill = (bw * pct.unwrap_or(20) as f32 / 100.0).max(8.0).min(bw);
        p.round_rect(RectF { w: fill, ..bar }, 2.0, crate::config::Rgba(0x38, 0xBD, 0xF8, 0xFF));
    }
    draw_buttons(p, ptr, r.x + INSET, r.y + 68.0, [(label, hit), (tr("What's New"), Hit::WhatsNew), (tr("Project page"), Hit::Project), (tr("Support Valtro"), Hit::Support)], hits);
}

/// What a theme card says: the built-in ones in the current language,
/// one of the user's own as it is named.
pub(super) fn theme_name(name: &str) -> String {
    let builtin = match name {
        config::WALLPAPER_THEME => k!("Wallpaper"),
        "glass" => k!("Glass"),
        "mono" => k!("Mono"),
        "black" => k!("Black"),
        "graphite" => k!("Graphite"),
        "light" => k!("Light"),
        "ocean" => k!("Ocean"),
        "forest" => k!("Forest"),
        "sunset" => k!("Sunset"),
        "rose" => k!("Rose"),
        "violet" => k!("Violet"),
        _ => return capitalise(name),
    };
    tr(builtin).to_string()
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
