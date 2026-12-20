//! Pure PCM synthesis for built-in Timer & Reminder alert presets.

use std::f32::consts::TAU;

pub const SAMPLE_RATE: u32 = 44_100;

/// Built-in alert preset options shown in Settings and config.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone {
    #[default]
    Chime,
    Radar,
    Bell,
    Pulse,
    Gentle,
    Custom,
}

impl Tone {
    pub const CHOICES: [(&'static str, &'static str); 6] = [
        ("chime", k!("Chime")),
        ("radar", k!("Radar")),
        ("bell", k!("Bell")),
        ("pulse", k!("Pulse")),
        ("gentle", k!("Gentle")),
        ("custom", k!("Custom")),
    ];

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "radar" => Self::Radar,
            "bell" => Self::Bell,
            "pulse" => Self::Pulse,
            "gentle" => Self::Gentle,
            "custom" => Self::Custom,
            _ => Self::Chime,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Chime => "chime",
            Self::Radar => "radar",
            Self::Bell => "bell",
            Self::Pulse => "pulse",
            Self::Gentle => "gentle",
            Self::Custom => "custom",
        }
    }
}

/// Decoded or synthesized mono/stereo 16-bit PCM clip ready for playback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcmClip {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

/// Synthesizes a clean looping musical phrase for any built-in `Tone` (fallback `Chime` for `Custom`).
pub fn synthesize(tone: Tone) -> PcmClip {
    match tone {
        Tone::Radar => radar(),
        Tone::Bell => bell(),
        Tone::Pulse => pulse(),
        Tone::Gentle => gentle(),
        Tone::Chime | Tone::Custom => chime(),
    }
}

fn render_notes(total_ms: u32, notes: &[(u32, u32, f32, f32, &[f32])]) -> PcmClip {
    let total = (SAMPLE_RATE as usize * total_ms as usize) / 1000;
    let mut mix = vec![0.0f32; total];
    for &(start_ms, dur_ms, freq, amp, partials) in notes {
        let s0 = (SAMPLE_RATE as usize * start_ms as usize) / 1000;
        let len = (SAMPLE_RATE as usize * dur_ms as usize) / 1000;
        let atk = (SAMPLE_RATE as f32 * 0.006).max(1.0);
        for i in 0..len {
            let idx = s0 + i;
            if idx >= total {
                break;
            }
            let t = i as f32 / SAMPLE_RATE as f32;
            let env_in = ((i as f32) / atk).min(1.0);
            let env_out = (-4.8 * (i as f32 / len.max(1) as f32)).exp();
            let mut val = 0.0f32;
            for (h, &weight) in partials.iter().enumerate() {
                val += weight * (TAU * freq * (h + 1) as f32 * t).sin();
            }
            mix[idx] += amp * env_in * env_out * val;
        }
    }
    let samples = mix.into_iter().map(|v| (v.tanh() * 29_500.0).round() as i16).collect();
    PcmClip { sample_rate: SAMPLE_RATE, channels: 1, samples }
}

fn chime() -> PcmClip {
    const P: &[f32] = &[1.0, 0.28, 0.10];
    render_notes(
        1650,
        &[
            (0, 720, 523.25, 0.34, P),   // C5
            (130, 740, 659.25, 0.34, P), // E5
            (260, 780, 783.99, 0.34, P), // G5
            (390, 900, 1046.50, 0.38, &[1.0, 0.22, 0.06]), // C6
        ],
    )
}

fn radar() -> PcmClip {
    const P: &[f32] = &[1.0, 0.35, 0.18, 0.08];
    render_notes(
        1150,
        &[
            (0, 140, 880.00, 0.42, P),
            (150, 140, 1046.50, 0.42, P),
            (310, 160, 1318.51, 0.44, P),
            (530, 140, 880.00, 0.40, P),
            (680, 180, 1318.51, 0.45, P),
        ],
    )
}

fn bell() -> PcmClip {
    const P: &[f32] = &[1.0, 0.42, 0.24, 0.12, 0.05];
    render_notes(
        1550,
        &[
            (0, 950, 698.46, 0.45, P),  // F5
            (460, 950, 932.33, 0.42, P), // Bb5
        ],
    )
}

fn pulse() -> PcmClip {
    const P: &[f32] = &[1.0, 0.20, 0.05];
    render_notes(
        1250,
        &[
            (0, 260, 587.33, 0.42, P),   // D5
            (220, 260, 880.00, 0.42, P), // A5
            (440, 420, 1174.66, 0.40, P), // D6
        ],
    )
}

fn gentle() -> PcmClip {
    const P: &[f32] = &[1.0, 0.15];
    render_notes(
        2000,
        &[
            (0, 1100, 440.00, 0.30, P),  // A4
            (280, 1100, 554.37, 0.28, P), // C#5
            (560, 1200, 659.25, 0.30, P), // E5
        ],
    )
}
