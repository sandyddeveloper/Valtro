//! macOS Eye Care (20-20-20) timer & offline procedural Rain / Brown Noise soundscape.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Soundscape {
    Off,
    Rain,
    BrownNoise,
}

#[derive(Clone, Debug)]
pub struct MacAmbient {
    pub soundscape: Soundscape,
    pub eyecare_secs_left: u32,
    pub eyecare_on: bool,
}

impl Default for MacAmbient {
    fn default() -> Self {
        Self {
            soundscape: Soundscape::Off,
            eyecare_secs_left: 20 * 60,
            eyecare_on: true,
        }
    }
}

impl MacAmbient {
    pub fn tick_1s(&mut self) {
        if !self.eyecare_on {
            return;
        }
        if self.eyecare_secs_left > 0 {
            self.eyecare_secs_left -= 1;
        } else {
            self.eyecare_secs_left = 20 * 60;
        }
    }

    pub fn eyecare_label(&self) -> String {
        format!("{:02}:{:02}", self.eyecare_secs_left / 60, self.eyecare_secs_left % 60)
    }
}

/// Generates a short deterministic PCM16 mono WAV buffer for offline ambient playback.
pub fn synth_noise_wav(kind: Soundscape, seconds: u32) -> Vec<u8> {
    let rate = 22_050u32;
    let samples = (rate * seconds) as usize;
    let data_bytes = (samples * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    let mut seed = 0x1234_5678u32;
    let mut acc = 0.0f32;
    for _ in 0..samples {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let white = ((seed >> 16) as f32 / 32768.0) - 1.0;
        let sample = match kind {
            Soundscape::BrownNoise => {
                acc = (acc + 0.02 * white) / 1.02;
                (acc * 2.4).clamp(-0.6, 0.6)
            }
            Soundscape::Rain => {
                acc = acc * 0.75 + white * 0.25;
                (acc * 0.45).clamp(-0.5, 0.5)
            }
            Soundscape::Off => 0.0,
        };
        let pcm = (sample * 32767.0) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}

#[cfg(target_os = "macos")]
pub fn apply_soundscape(kind: Soundscape) {
    let _ = std::process::Command::new("killall").arg("afplay").output();
    if kind == Soundscape::Off {
        return;
    }
    let path = std::env::temp_dir().join("valtro_ambient.wav");
    if std::fs::write(&path, synth_noise_wav(kind, 12)).is_ok() {
        let _ = std::process::Command::new("afplay").arg(&path).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_and_eyecare_tick_are_valid() {
        let wav = synth_noise_wav(Soundscape::Rain, 1);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 22_050 * 2);
        let mut a = MacAmbient::default();
        a.tick_1s();
        assert_eq!(a.eyecare_label(), "19:59");
    }
}
