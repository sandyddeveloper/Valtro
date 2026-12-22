//! Dedicated low-CPU procedural PCM soundscape mixer on its own `waveOut`
//! thread (`ambient-mixer`), sleeping at 0% CPU whenever silent.
//! Completely independent from `src/sound/player.rs` so alarms are unaffected.

use std::f32::consts::TAU;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE,
    waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
};

use super::ambient::{self, AmbientState, LAYER_COUNT, Layer};

pub const SAMPLE_RATE: u32 = 44_100;
const CHUNK_MS: usize = 100;
const PING_PONG: usize = 3;

static WAKE: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());
static WORKER: OnceLock<()> = OnceLock::new();

/// Ensures the background `ambient-mixer` thread is started and wakes it.
pub fn notify() {
    WORKER.get_or_init(|| {
        let _ = std::thread::Builder::new().name("ambient-mixer".into()).spawn(worker_loop);
    });
    if let Ok(mut seq) = WAKE.0.lock() {
        *seq = seq.wrapping_add(1);
        WAKE.1.notify_all();
    }
}

fn worker_loop() {
    let mut synth = Synth::new(0xA1B2_C3D4_E5F6_0718);
    loop {
        if !ambient::snapshot().is_audible() {
            let Ok(mut seq) = WAKE.0.lock() else { return };
            while !ambient::snapshot().is_audible() {
                let Ok(g) = WAKE.1.wait(seq) else { return };
                seq = g;
            }
            continue;
        }
        stream_while_audible(&mut synth);
    }
}

fn stream_while_audible(synth: &mut Synth) {
    let wfx = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut hwo = HWAVEOUT::default();
    if unsafe { waveOutOpen(Some(&mut hwo), WAVE_MAPPER, &wfx, None, None, CALLBACK_NULL) } != 0 {
        std::thread::sleep(Duration::from_millis(250));
        return;
    }
    let chunk_samples = (SAMPLE_RATE as usize * CHUNK_MS) / 1000;
    let (mut pcm, mut prepared) = (vec![0i16; chunk_samples], [false; PING_PONG]);
    let mut bufs: Vec<Vec<u8>> = (0..PING_PONG).map(|_| vec![0u8; chunk_samples * 2]).collect();
    let mut hdrs: Vec<WAVEHDR> = vec![WAVEHDR::default(); PING_PONG];
    let hdr_sz = size_of::<WAVEHDR>() as u32;

    synth.fade = 0.0;
    while ambient::snapshot().is_audible() {
        let state = ambient::snapshot();
        for slot in 0..PING_PONG {
            if prepared[slot] {
                if (hdrs[slot].dwFlags & WHDR_DONE) == 0 { continue; }
                unsafe { let _ = waveOutUnprepareHeader(hwo, &mut hdrs[slot], hdr_sz); }
                prepared[slot] = false;
            }
            synth.render_mix(&state, &mut pcm);
            for (i, &s) in pcm.iter().enumerate() {
                let b = s.to_le_bytes();
                (bufs[slot][i * 2], bufs[slot][i * 2 + 1]) = (b[0], b[1]);
            }
            hdrs[slot] = WAVEHDR { lpData: windows::core::PSTR(bufs[slot].as_mut_ptr()), dwBufferLength: (chunk_samples * 2) as u32, ..Default::default() };
            unsafe {
                if waveOutPrepareHeader(hwo, &mut hdrs[slot], hdr_sz) == 0 && waveOutWrite(hwo, &mut hdrs[slot], hdr_sz) == 0 {
                    prepared[slot] = true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    unsafe {
        let _ = waveOutReset(hwo);
        for slot in 0..PING_PONG {
            if prepared[slot] { let _ = waveOutUnprepareHeader(hwo, &mut hdrs[slot], hdr_sz); }
        }
        let _ = waveOutClose(hwo);
    }
}

/// Real-time 4-layer pure-Rust acoustic synthesizer.
pub struct Synth {
    rng: u64,
    pink: [f32; 7],
    drop_phase: f32,
    drop_freq: f32,
    drop_amp: f32,
    wind_lfo_a: f32,
    wind_lfo_b: f32,
    wind_lp1: f32,
    wind_lp2: f32,
    chord_phase: [f32; 3],
    drift_phase: f32,
    vinyl_lp: f32,
    brown: f32,
    brown_dc: f32,
    gains: [f32; LAYER_COUNT],
    fade: f32,
}

impl Synth {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: seed.max(1),
            pink: [0.0; 7],
            drop_phase: 0.0,
            drop_freq: 1400.0,
            drop_amp: 0.0,
            wind_lfo_a: 0.0,
            wind_lfo_b: 0.0,
            wind_lp1: 0.0,
            wind_lp2: 0.0,
            chord_phase: [0.0; 3],
            drift_phase: 0.0,
            vinyl_lp: 0.0,
            brown: 0.0,
            brown_dc: 0.0,
            gains: [0.0; LAYER_COUNT],
            fade: 1.0,
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    #[inline]
    fn white(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32 / (1u64 << 23) as f32) - 1.0
    }

    #[inline]
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    #[inline]
    fn sample_rain(&mut self) -> f32 {
        let w = self.white();
        let p = &mut self.pink;
        p[0] = 0.99886 * p[0] + w * 0.0555179;
        p[1] = 0.99332 * p[1] + w * 0.0750759;
        p[2] = 0.96900 * p[2] + w * 0.1538520;
        p[3] = 0.86650 * p[3] + w * 0.3104856;
        p[4] = 0.55000 * p[4] + w * 0.5329522;
        p[5] = -0.7616 * p[5] - w * 0.0168980;
        let bed = (p[0] + p[1] + p[2] + p[3] + p[4] + p[5] + p[6] + w * 0.5362) * 0.055;
        p[6] = w * 0.115926;

        if self.drop_amp < 0.001 && self.unit() < 0.0011 {
            self.drop_freq = 900.0 + self.unit() * 1700.0;
            self.drop_amp = 0.12 + self.unit() * 0.14;
            self.drop_phase = 0.0;
        }
        let drop = if self.drop_amp > 0.0005 {
            self.drop_phase = (self.drop_phase + TAU * self.drop_freq / SAMPLE_RATE as f32) % TAU;
            let val = self.drop_phase.sin() * self.drop_amp;
            self.drop_amp *= 0.9965;
            val
        } else {
            0.0
        };
        bed + drop
    }

    #[inline]
    fn sample_wind(&mut self) -> f32 {
        self.wind_lfo_a = (self.wind_lfo_a + TAU * 0.09 / SAMPLE_RATE as f32) % TAU;
        self.wind_lfo_b = (self.wind_lfo_b + TAU * 0.23 / SAMPLE_RATE as f32) % TAU;
        let breath = (0.5 + 0.35 * self.wind_lfo_a.sin() + 0.15 * self.wind_lfo_b.cos()).clamp(0.0, 1.0);
        let cutoff = 0.012 + 0.055 * breath;
        let w = self.white();
        self.wind_lp1 += cutoff * (w - self.wind_lp1);
        self.wind_lp2 += cutoff * (self.wind_lp1 - self.wind_lp2);
        self.wind_lp2 * (0.65 + 0.55 * breath) * 1.4
    }

    #[inline]
    fn sample_lofi(&mut self) -> f32 {
        self.drift_phase = (self.drift_phase + TAU * 0.18 / SAMPLE_RATE as f32) % TAU;
        let drift = 1.0 + 0.0032 * self.drift_phase.sin();
        const FREQS: [f32; 3] = [110.0, 164.81, 220.0];
        const WEIGHTS: [f32; 3] = [0.46, 0.30, 0.24];
        let mut chord = 0.0;
        for i in 0..3 {
            let det = if i == 1 { drift } else { 1.0 + (drift - 1.0) * 0.45 };
            self.chord_phase[i] = (self.chord_phase[i] + TAU * FREQS[i] * det / SAMPLE_RATE as f32) % TAU;
            chord += WEIGHTS[i] * self.chord_phase[i].sin();
        }
        let w = self.white();
        self.vinyl_lp += 0.08 * (w - self.vinyl_lp);
        let crackle = if self.unit() < 0.00018 { w * 0.22 } else { 0.0 };
        chord * 0.30 + self.vinyl_lp * 0.03 + crackle
    }

    #[inline]
    fn sample_brown(&mut self) -> f32 {
        self.brown = (self.brown + 0.02 * self.white()) / 1.02;
        let out = self.brown - self.brown_dc;
        self.brown_dc += 0.002 * out;
        out * 2.8
    }

    /// Renders `out.len()` mono 16-bit PCM samples; returns `false` and zeroes on silence.
    pub fn render_mix(&mut self, state: &AmbientState, out: &mut [i16]) -> bool {
        if !state.is_audible() {
            out.fill(0);
            self.fade = 0.0;
            return false;
        }
        let master = f32::from(state.master.min(100)) / 100.0;
        let targets = state.layers.map(|v| f32::from(v.min(100)) / 100.0);
        for s in out.iter_mut() {
            self.fade += 0.0012 * (1.0 - self.fade);
            let mut sum = 0.0f32;
            for (i, &target) in targets.iter().enumerate() {
                self.gains[i] += 0.002 * (target - self.gains[i]);
                if self.gains[i] < 0.0005 { continue; }
                let val = match i {
                    0 => self.sample_rain(),
                    1 => self.sample_wind(),
                    2 => self.sample_lofi(),
                    _ => self.sample_brown(),
                };
                sum += val * self.gains[i];
            }
            let limited = (sum * master * self.fade).tanh();
            *s = (limited * 29_000.0).round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        }
        true
    }
}

/// Synthesizes a single isolated layer for tests or offline inspection.
pub fn render_layer(layer: Layer, frames: usize) -> Vec<i16> {
    let mut synth = Synth::new(0x5EED_1234_ABCD_5678);
    let mut layers = [0u8; LAYER_COUNT];
    layers[layer.index()] = 100;
    let state = AmbientState { enabled: true, layers, master: 100, ..AmbientState::default() };
    let mut buf = vec![0i16; frames];
    synth.render_mix(&state, &mut buf);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layer_generates_non_silent_bounded_pcm() {
        for layer in Layer::ALL {
            let pcm = render_layer(layer, 4096);
            assert_eq!(pcm.len(), 4096);
            let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
            assert!(peak > 50, "layer {layer:?} was unexpectedly silent (peak={peak})");
            assert!(peak < i16::MAX as u16, "layer {layer:?} clipped at full scale");
        }
    }

    #[test]
    fn disabled_or_zero_volume_mix_produces_exact_silence() {
        let mut synth = Synth::new(42);
        let mut buf = vec![123i16; 512];
        for state in [
            AmbientState { enabled: false, layers: [80; 4], master: 100, ..AmbientState::default() },
            AmbientState { enabled: true, layers: [0; 4], master: 100, ..AmbientState::default() },
            AmbientState { enabled: true, layers: [80; 4], master: 0, ..AmbientState::default() },
        ] {
            assert!(!synth.render_mix(&state, &mut buf));
            assert!(buf.iter().all(|&s| s == 0));
        }
    }
}
