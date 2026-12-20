//! Settings cards for Timer & Reminder sound presets, custom audio files, and playback preview.

use super::widgets::{self, INSET, Pointer, faint};
use crate::config::Config;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::sound::{self, tones::Tone};
use crate::ui::painter::{Painter, TextStyle};

/// Which alarm slot a Settings sound card configures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundTarget {
    Timer,
    Reminder,
}

impl SoundTarget {
    pub fn table_keys(self) -> (&'static str, &'static str) {
        match self {
            SoundTarget::Timer => ("timer_tone", "timer_custom"),
            SoundTarget::Reminder => ("reminder_tone", "reminder_custom"),
        }
    }

    pub fn current<'a>(self, cfg: &'a Config) -> (&'a str, &'a str) {
        match self {
            SoundTarget::Timer => (&cfg.sounds.timer_tone, &cfg.sounds.timer_custom),
            SoundTarget::Reminder => (&cfg.sounds.reminder_tone, &cfg.sounds.reminder_custom),
        }
    }
}

/// Interactive click actions emitted by a `SoundTarget` Settings card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundHit {
    Tone(SoundTarget, &'static str),
    Browse(SoundTarget),
    Test(SoundTarget),
    Clear(SoundTarget),
}

pub fn height(w: f32) -> f32 {
    if w < 520.0 { 214.0 } else { 176.0 }
}

pub fn draw(p: &mut Painter, ptr: &Pointer, r: RectF, target: SoundTarget, cfg: &Config, hits: &mut Vec<(RectF, SoundHit)>) {
    let x0 = r.x + INSET;
    let (tone_raw, custom_path) = target.current(cfg);
    let chosen_key = Tone::parse(tone_raw).key();
    let names: Vec<&str> = Tone::CHOICES.iter().map(|(_, label)| tr(label)).collect();
    let two_rows = r.w < 520.0 || widgets::segments_width(p, &names) > r.w - 2.0 * INSET;
    if two_rows {
        for (ri, slice) in [&Tone::CHOICES[..3], &Tone::CHOICES[3..]].into_iter().enumerate() {
            let sub_names: Vec<&str> = slice.iter().map(|(_, l)| tr(l)).collect();
            let chosen = slice.iter().position(|(key, _)| *key == chosen_key);
            let segs = widgets::segments(p, ptr, x0, r.y + 76.0 + ri as f32 * 38.0, &sub_names, chosen);
            hits.extend(segs.into_iter().zip(slice.iter()).map(|(sr, (key, _))| (sr, SoundHit::Tone(target, key))));
        }
    } else {
        let chosen = Tone::CHOICES.iter().position(|(key, _)| *key == chosen_key);
        let segs = widgets::segments(p, ptr, x0, r.y + 76.0, &names, chosen);
        hits.extend(segs.into_iter().zip(Tone::CHOICES).map(|(sr, (key, _))| (sr, SoundHit::Tone(target, key))));
    }

    let y_off = if two_rows { 38.0 } else { 0.0 };
    let label = match sound::custom_label(custom_path) {
        Some(name) => trf("Custom file: {}", &[&name]),
        None => tr("No custom file selected (.wav, .mp3, .m4a, .flac)").into(),
    };
    let st = TextStyle { size: 12.0, color: faint(0xA4), ellipsis: true, ..TextStyle::default() };
    p.text(&label, RectF { x: x0, y: r.y + 100.0 + y_off, w: (r.w - 2.0 * INSET).max(80.0), h: 20.0 }, &st);

    let btn_y = r.y + 128.0 + y_off;
    let browse = widgets::button(p, ptr, x0, btn_y, tr("Choose file…"));
    hits.push((browse, SoundHit::Browse(target)));

    let test_lbl = if sound::is_previewing() { tr("Stop preview") } else { tr("Test") };
    let test = widgets::button(p, ptr, browse.x + browse.w + 10.0, btn_y, test_lbl);
    hits.push((test, SoundHit::Test(target)));

    if !custom_path.trim().is_empty() {
        let clear = widgets::button(p, ptr, test.x + test.w + 10.0, btn_y, tr("Clear"));
        hits.push((clear, SoundHit::Clear(target)));
    }
}
