//! Dedicated non-blocking `waveOut` PCM playback engine supporting instant cancellation and seamless looping.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEHDR, WHDR_DONE, waveOutClose, waveOutOpen,
    waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
};

use super::tones::PcmClip;

const CHUNK_MS: usize = 80;
const PING_PONG: usize = 3;

struct PlayRequest {
    epoch: u64,
    clip: PcmClip,
    looped: bool,
    volume: f32,
}

struct Shared {
    epoch: AtomicU64,
    playing: AtomicBool,
    slot: Mutex<Option<PlayRequest>>,
    wake: Condvar,
}

static SHARED: Shared = Shared {
    epoch: AtomicU64::new(0),
    playing: AtomicBool::new(false),
    slot: Mutex::new(None),
    wake: Condvar::new(),
};
static WORKER: std::sync::OnceLock<()> = std::sync::OnceLock::new();

fn ensure_worker() {
    WORKER.get_or_init(|| {
        let _ = std::thread::Builder::new().name("sound-player".into()).spawn(worker_loop);
    });
}

/// Immediately starts playing `clip` (canceling any prior playback); loops until `stop()` if `looped`.
pub fn play(clip: PcmClip, looped: bool, volume_pct: u8) {
    if clip.samples.is_empty() {
        return;
    }
    ensure_worker();
    let epoch = SHARED.epoch.fetch_add(1, Ordering::SeqCst) + 1;
    let volume = (f32::from(volume_pct.clamp(5, 100)) / 100.0).clamp(0.05, 1.0);
    if let Ok(mut guard) = SHARED.slot.lock() {
        *guard = Some(PlayRequest { epoch, clip, looped, volume });
        SHARED.playing.store(true, Ordering::SeqCst);
        SHARED.wake.notify_all();
    }
}

/// Immediately halts all playback (safe to call from any thread).
pub fn stop() {
    SHARED.epoch.fetch_add(1, Ordering::SeqCst);
    SHARED.playing.store(false, Ordering::SeqCst);
    if let Ok(mut guard) = SHARED.slot.lock() {
        *guard = None;
        SHARED.wake.notify_all();
    }
}

pub fn is_playing() -> bool {
    SHARED.playing.load(Ordering::SeqCst)
}

fn worker_loop() {
    loop {
        let req = {
            let Ok(mut guard) = SHARED.slot.lock() else { return };
            while guard.is_none() {
                let Ok(g) = SHARED.wake.wait(guard) else { return };
                guard = g;
            }
            guard.take()
        };
        let Some(req) = req else { continue };
        stream_request(&req);
        if SHARED.epoch.load(Ordering::SeqCst) == req.epoch {
            SHARED.playing.store(false, Ordering::SeqCst);
        }
    }
}

fn scaled_samples(clip: &PcmClip, volume: f32) -> Vec<i16> {
    if (volume - 1.0).abs() < 0.01 {
        return clip.samples.clone();
    }
    clip.samples
        .iter()
        .map(|&s| (f32::from(s) * volume).round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16)
        .collect()
}

fn stream_request(req: &PlayRequest) {
    let samples = scaled_samples(&req.clip, req.volume);
    let channels = req.clip.channels.max(1);
    let rate = req.clip.sample_rate.max(8_000);
    let block_align = channels * 2;
    let wfx = windows::Win32::Media::Audio::WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: channels,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * u32::from(block_align),
        nBlockAlign: block_align,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut hwo = HWAVEOUT::default();
    if unsafe { waveOutOpen(Some(&mut hwo), WAVE_MAPPER, &wfx, None, None, CALLBACK_NULL) } != 0 {
        return;
    }
    let chunk_samples = ((rate as usize * CHUNK_MS) / 1000 * usize::from(channels)).max(usize::from(channels) * 256);
    let mut bufs: Vec<Vec<u8>> = (0..PING_PONG).map(|_| vec![0u8; chunk_samples * 2]).collect();
    let mut hdrs: Vec<WAVEHDR> = vec![WAVEHDR::default(); PING_PONG];
    let mut prepared = [false; PING_PONG];
    let mut cursor = 0usize;
    let mut finished = false;
    loop {
        if SHARED.epoch.load(Ordering::SeqCst) != req.epoch {
            break;
        }
        let mut any_queued = false;
        for slot in 0..PING_PONG {
            if prepared[slot] {
                if (hdrs[slot].dwFlags & WHDR_DONE) == 0 {
                    any_queued = true;
                    continue;
                }
                unsafe {
                    let _ = waveOutUnprepareHeader(hwo, &mut hdrs[slot], size_of::<WAVEHDR>() as u32);
                }
                prepared[slot] = false;
            }
            if finished {
                continue;
            }
            let filled = fill_pcm_chunk(&samples, &mut cursor, req.looped, &mut bufs[slot]);
            if filled == 0 {
                finished = true;
                continue;
            }
            hdrs[slot] = WAVEHDR {
                lpData: windows::core::PSTR(bufs[slot].as_mut_ptr()),
                dwBufferLength: filled as u32,
                ..Default::default()
            };
            unsafe {
                if waveOutPrepareHeader(hwo, &mut hdrs[slot], size_of::<WAVEHDR>() as u32) == 0
                    && waveOutWrite(hwo, &mut hdrs[slot], size_of::<WAVEHDR>() as u32) == 0
                {
                    prepared[slot] = true;
                    any_queued = true;
                }
            }
        }
        if finished && !any_queued {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    unsafe {
        let _ = waveOutReset(hwo);
        for slot in 0..PING_PONG {
            if prepared[slot] {
                let _ = waveOutUnprepareHeader(hwo, &mut hdrs[slot], size_of::<WAVEHDR>() as u32);
            }
        }
        let _ = waveOutClose(hwo);
    }
}

fn fill_pcm_chunk(samples: &[i16], cursor: &mut usize, looped: bool, out: &mut [u8]) -> usize {
    let cap = out.len() / 2;
    let mut written = 0usize;
    while written < cap {
        if *cursor >= samples.len() {
            if !looped || samples.is_empty() {
                break;
            }
            *cursor = 0;
        }
        let left = (samples.len() - *cursor).min(cap - written);
        for &s in &samples[*cursor..*cursor + left] {
            let bytes = s.to_le_bytes();
            let at = written * 2;
            out[at] = bytes[0];
            out[at + 1] = bytes[1];
            written += 1;
        }
        *cursor += left;
    }
    written * 2
}
