//! Alert & reminder sound engine: synthesized presets, custom audio decoding,
//! continuous loop until turned off, and one-shot preview playback.

pub mod ambient;
pub mod ambient_player;
mod decode;
mod player;
pub mod tones;

use std::path::Path;
use std::sync::Mutex;

use crate::config::SoundsCfg;
use tones::{PcmClip, Tone};

pub use decode::pick_audio_file;

/// Which subsystem currently owns a ringing alarm lock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AlertSource {
    Timer,
    Reminder,
}

#[derive(Default)]
struct AlarmState {
    timer: bool,
    reminder: bool,
    previewing: bool,
}

impl AlarmState {
    fn any_alarm(&self) -> bool {
        self.timer || self.reminder
    }
}

static STATE: Mutex<AlarmState> = Mutex::new(AlarmState { timer: false, reminder: false, previewing: false });

/// Resolves either a user's custom audio file (with clean `Chime` fallback) or a synthesized preset.
pub fn resolve_clip(tone: &str, custom_path: &str) -> PcmClip {
    let parsed = Tone::parse(tone);
    if parsed == Tone::Custom && !custom_path.trim().is_empty() {
        if let Some(clip) = decode::load_file(Path::new(custom_path.trim())) {
            return clip;
        }
    }
    tones::synthesize(parsed)
}

/// Starts or refreshes an active ringing alarm for `source`, looping until `stop_alarm(source)` when configured.
pub fn start_alarm(source: AlertSource, cfg: &SoundsCfg) {
    let (tone, custom) = match source {
        AlertSource::Timer => (cfg.timer_tone.as_str(), cfg.timer_custom.as_str()),
        AlertSource::Reminder => (cfg.reminder_tone.as_str(), cfg.reminder_custom.as_str()),
    };
    if let Ok(mut s) = STATE.lock() {
        s.previewing = false;
        match source {
            AlertSource::Timer => s.timer = true,
            AlertSource::Reminder => s.reminder = true,
        }
    }
    player::play(resolve_clip(tone, custom), cfg.repeat_until_off, cfg.volume);
}

/// Plays a non-looping chime (used for Focus Work→Break transition or gentle calendar event notice).
pub fn play_once(tone: &str, custom_path: &str, volume: u8) {
    if any_ringing() {
        return;
    }
    if let Ok(mut s) = STATE.lock() {
        s.previewing = false;
    }
    player::play(resolve_clip(tone, custom_path), false, volume);
}

/// Plays a one-shot preview from Settings (stopping any existing preview).
pub fn preview(tone: &str, custom_path: &str, volume: u8) {
    if any_ringing() {
        return;
    }
    if let Ok(mut s) = STATE.lock() {
        s.previewing = true;
    }
    player::play(resolve_clip(tone, custom_path), false, volume);
}

/// Stops an active preview playback without affecting real alarms.
pub fn stop_preview() {
    let Ok(mut s) = STATE.lock() else { return };
    if s.previewing && !s.any_alarm() {
        s.previewing = false;
        player::stop();
    }
}

pub fn is_previewing() -> bool {
    STATE.lock().is_ok_and(|s| s.previewing && player::is_playing())
}

/// Clears one alarm source and halts audio immediately once no active alarm sources remain.
pub fn stop_alarm(source: AlertSource) {
    let Ok(mut s) = STATE.lock() else {
        player::stop();
        return;
    };
    match source {
        AlertSource::Timer => s.timer = false,
        AlertSource::Reminder => s.reminder = false,
    }
    if !s.any_alarm() {
        s.previewing = false;
        player::stop();
    }
}

/// Silences all active alarms and previews immediately.
pub fn stop_all() {
    if let Ok(mut s) = STATE.lock() {
        *s = AlarmState::default();
    }
    player::stop();
}

pub fn is_ringing(source: AlertSource) -> bool {
    STATE.lock().is_ok_and(|s| match source {
        AlertSource::Timer => s.timer,
        AlertSource::Reminder => s.reminder,
    })
}

pub fn any_ringing() -> bool {
    STATE.lock().is_ok_and(|s| s.any_alarm())
}

/// Returns just the file name of a custom audio path for compact UI labels.
pub fn custom_label(path: &str) -> Option<String> {
    let p = path.trim();
    if p.is_empty() {
        return None;
    }
    Path::new(p).file_name().and_then(|n| n.to_str()).map(str::to_string).or_else(|| Some(p.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_tone_falls_back_gracefully_and_built_ins_render_non_empty() {
        for (key, _) in Tone::CHOICES {
            let clip = resolve_clip(key, "C:\\does-not-exist-alarm-sound.mp3");
            assert!(!clip.samples.is_empty(), "preset {key}");
            assert_eq!(clip.sample_rate, tones::SAMPLE_RATE);
        }
    }

    #[test]
    fn wav_round_trip_decodes_cleanly() {
        let dir = crate::config::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let clip = tones::synthesize(Tone::Pulse);
        let mut wav = Vec::with_capacity(44 + clip.samples.len() * 2);
        let data_len = (clip.samples.len() * 2) as u32;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&clip.channels.to_le_bytes());
        wav.extend_from_slice(&clip.sample_rate.to_le_bytes());
        wav.extend_from_slice(&(clip.sample_rate * u32::from(clip.channels) * 2).to_le_bytes());
        wav.extend_from_slice(&(clip.channels * 2).to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for s in &clip.samples {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        let parsed = decode::parse_pcm_wav(&wav).expect("valid wav");
        assert_eq!(parsed, clip);
    }

    #[test]
    fn alarm_locks_stay_active_until_every_source_turns_off() {
        stop_all();
        if let Ok(mut s) = STATE.lock() {
            s.timer = true;
            s.reminder = true;
        }
        assert!(any_ringing());
        stop_alarm(AlertSource::Timer);
        assert!(!is_ringing(AlertSource::Timer));
        assert!(is_ringing(AlertSource::Reminder));
        assert!(any_ringing());
        stop_alarm(AlertSource::Reminder);
        assert!(!any_ringing());
    }
}
