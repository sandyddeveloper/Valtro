//! Lock-free state, persistence (`data/ambient_mixer.json`), and weather/Focus
//! sync helpers for the procedural ambient soundscape mixer.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::ambient_player;
use crate::config::data_dir;
use crate::kept;

pub const LAYER_COUNT: usize = 4;

/// Independent acoustic synthesis layers mixed in real time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Rain = 0,
    Wind = 1,
    LofiHum = 2,
    BrownNoise = 3,
}

impl Layer {
    pub const ALL: [Layer; LAYER_COUNT] = [
        Layer::Rain,
        Layer::Wind,
        Layer::LofiHum,
        Layer::BrownNoise,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn key_label(self) -> &'static str {
        match self {
            Layer::Rain => k!("Rain"),
            Layer::Wind => k!("Wind"),
            Layer::LofiHum => k!("Lo-Fi Hum"),
            Layer::BrownNoise => k!("Brown Noise"),
        }
    }
}

/// Persisted ambient mixer state saved to `data/ambient_mixer.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AmbientState {
    pub enabled: bool,
    pub sync_focus: bool,
    pub sync_weather: bool,
    pub layers: [u8; LAYER_COUNT],
    pub master: u8,
}

impl Default for AmbientState {
    fn default() -> Self {
        Self {
            enabled: false,
            sync_focus: false,
            sync_weather: false,
            layers: [55, 25, 40, 20],
            master: 70,
        }
    }
}

impl AmbientState {
    /// Returns true when playback is enabled and at least one layer produces sound.
    pub fn is_audible(&self) -> bool {
        self.enabled && self.master > 0 && self.layers.iter().any(|&v| v > 0)
    }

    /// Clamps all volume values to `0..=100`.
    pub fn normalized(mut self) -> Self {
        for v in &mut self.layers {
            *v = (*v).min(100);
        }
        self.master = self.master.min(100);
        self
    }
}

const BIT_ENABLED: u64 = 1 << 40;
const BIT_SYNC_FOCUS: u64 = 1 << 41;
const BIT_SYNC_WEATHER: u64 = 1 << 42;
const BIT_INIT: u64 = 1 << 43;

/// Packed atomic snapshot: zero locks on the real-time `waveOut` mixer thread.
static ATOMIC_STATE: AtomicU64 = AtomicU64::new(0);

pub(crate) fn pack(s: AmbientState) -> u64 {
    let s = s.normalized();
    let mut bits = u64::from(s.layers[0])
        | (u64::from(s.layers[1]) << 8)
        | (u64::from(s.layers[2]) << 16)
        | (u64::from(s.layers[3]) << 24)
        | (u64::from(s.master) << 32)
        | BIT_INIT;
    if s.enabled {
        bits |= BIT_ENABLED;
    }
    if s.sync_focus {
        bits |= BIT_SYNC_FOCUS;
    }
    if s.sync_weather {
        bits |= BIT_SYNC_WEATHER;
    }
    bits
}

pub(crate) fn unpack(bits: u64) -> AmbientState {
    AmbientState {
        enabled: (bits & BIT_ENABLED) != 0,
        sync_focus: (bits & BIT_SYNC_FOCUS) != 0,
        sync_weather: (bits & BIT_SYNC_WEATHER) != 0,
        layers: [
            (bits & 0xFF).min(100) as u8,
            ((bits >> 8) & 0xFF).min(100) as u8,
            ((bits >> 16) & 0xFF).min(100) as u8,
            ((bits >> 24) & 0xFF).min(100) as u8,
        ],
        master: ((bits >> 32) & 0xFF).min(100) as u8,
    }
}

fn state_path() -> PathBuf {
    data_dir().join("ambient_mixer.json")
}

/// Loads persisted mixer state from disk, seeds the atomic snapshot, and wakes the player if audible.
pub fn load() -> AmbientState {
    let state = kept::load::<AmbientState>(&state_path()).normalized();
    ATOMIC_STATE.store(pack(state), Ordering::Release);
    if state.is_audible() {
        ambient_player::notify();
    }
    state
}

/// Fast lock-free read of the active mixer state (loads from disk once if uninitialized).
pub fn snapshot() -> AmbientState {
    let raw = ATOMIC_STATE.load(Ordering::Acquire);
    if (raw & BIT_INIT) == 0 {
        return load();
    }
    unpack(raw)
}

/// Updates the lock-free snapshot, wakes/sleeps the audio thread, and persists to `data/ambient_mixer.json`.
pub fn apply(state: AmbientState) -> AmbientState {
    let clean = state.normalized();
    ATOMIC_STATE.store(pack(clean), Ordering::Release);
    ambient_player::notify();
    let _ = kept::save(&state_path(), &clean);
    clean
}

/// Toggles master soundscape playback on/off.
pub fn toggle_play() -> AmbientState {
    let mut s = snapshot();
    s.enabled = !s.enabled;
    apply(s)
}

/// Toggles automatic Focus-session synchronization.
pub fn toggle_focus_sync() -> AmbientState {
    let mut s = snapshot();
    s.sync_focus = !s.sync_focus;
    apply(s)
}

/// Toggles automatic weather-sky synchronization.
pub fn toggle_weather_sync() -> AmbientState {
    let mut s = snapshot();
    s.sync_weather = !s.sync_weather;
    apply(s)
}

/// Sets one layer's volume (`0..=100`).
pub fn set_layer(idx: usize, volume: u8) -> AmbientState {
    let mut s = snapshot();
    if let Some(slot) = s.layers.get_mut(idx) {
        *slot = volume.min(100);
    }
    apply(s)
}

/// Sets master output volume (`0..=100`).
#[allow(dead_code)]
pub fn set_master(volume: u8) -> AmbientState {
    let mut s = snapshot();
    s.master = volume.min(100);
    apply(s)
}

/// Maps a weather condition description to a cozy 4-layer ambient preset `[Rain, Wind, LofiHum, BrownNoise]`.
pub fn preset_for_weather(sky: &str) -> [u8; LAYER_COUNT] {
    let low = sky.to_ascii_lowercase();
    if low.contains("storm") || low.contains("thunder") {
        [85, 55, 10, 25]
    } else if low.contains("rain") || low.contains("drizzle") || low.contains("shower") {
        [75, 25, 15, 20]
    } else if low.contains("wind") || low.contains("cloud") || low.contains("fog") || low.contains("mist") || low.contains("snow") || low.contains("partly") || low.contains("overcast") {
        [15, 70, 25, 20]
    } else {
        // Clear, sunny, or night sky: warm Lo-Fi Hum + soft Brown Noise.
        [0, 10, 60, 40]
    }
}

/// Starts or pauses ambient playback when a Focus session changes state (if `sync_focus` is enabled).
pub fn sync_focus_active(active: bool) {
    let mut s = snapshot();
    if s.sync_focus && s.enabled != active {
        s.enabled = active;
        apply(s);
    }
}

/// Adjusts layer volumes to match live weather sky conditions (if `sync_weather` is enabled).
pub fn sync_weather_sky(sky: &str) {
    let mut s = snapshot();
    if !s.sync_weather {
        return;
    }
    let next = preset_for_weather(sky);
    if s.layers != next {
        s.layers = next;
        apply(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_pack_round_trips_all_fields_and_clamps() {
        let s = AmbientState {
            enabled: true,
            sync_focus: true,
            sync_weather: false,
            layers: [120, 42, 0, 88],
            master: 250,
        };
        let back = unpack(pack(s));
        assert!(back.enabled && back.sync_focus && !back.sync_weather);
        assert_eq!(back.layers, [100, 42, 0, 88]);
        assert_eq!(back.master, 100);
        assert!(back.is_audible());
    }

    #[test]
    fn weather_presets_match_rain_wind_and_clear_skies() {
        let storm = preset_for_weather("Thunderstorm");
        let rain = preset_for_weather("Light rain");
        let wind = preset_for_weather("Partly cloudy");
        let clear = preset_for_weather("Clear sky");
        let night = preset_for_weather("Clear night");
        assert!(storm[Layer::Rain.index()] > storm[Layer::LofiHum.index()]);
        assert!(rain[Layer::Rain.index()] >= 70);
        assert!(wind[Layer::Wind.index()] >= 65);
        assert!(clear[Layer::LofiHum.index()] >= 50 && clear[Layer::BrownNoise.index()] >= 30);
        assert_eq!(clear, night);
    }
}
