//! Dual-tier FPS reader: `DxgKrnl` ETW Present trace + universal DWM compositor fallback.

use std::collections::VecDeque;
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::FpsSource;
use super::fps_etw::EtwSession;

const DWM_TIMEOUT_MS: u64 = 1500;

/// Snapshot emitted for one sampling tick.
#[derive(Clone, Debug, Default)]
pub struct FpsReading {
    pub fps: f32,
    pub avg: f32,
    pub low_1pct: f32,
    pub source: FpsSource,
    pub target_app: Option<String>,
}

/// Pure sliding window computing current FPS, rolling average, and 1% low from frame intervals.
#[derive(Default)]
pub(crate) struct FrameMath {
    frames_ms: VecDeque<f32>,
    history_fps: VecDeque<f32>,
}

impl FrameMath {
    pub fn record_deltas(&mut self, deltas_ms: &[f32]) {
        for &dt in deltas_ms {
            if dt > 0.1 && dt < 1000.0 {
                if self.frames_ms.len() >= 180 {
                    self.frames_ms.pop_front();
                }
                self.frames_ms.push_back(dt);
            }
        }
    }

    pub fn push_sample(&mut self, fps: f32) -> (f32, f32, f32) {
        if self.history_fps.len() >= 30 {
            self.history_fps.pop_front();
        }
        self.history_fps.push_back(fps);
        let avg = if self.history_fps.is_empty() {
            fps
        } else {
            self.history_fps.iter().sum::<f32>() / self.history_fps.len() as f32
        };
        let low = low_1pct(&self.frames_ms).unwrap_or(fps.min(avg));
        (fps, avg, low)
    }
}

pub(crate) fn median_fps(deltas_ms: &[f32]) -> Option<f32> {
    let mut valid: Vec<f32> = deltas_ms.iter().copied().filter(|&d| d >= 2.0 && d < 500.0).collect();
    if valid.len() < 4 {
        return None;
    }
    valid.sort_by(|a, b| a.total_cmp(b));
    let mid = valid[valid.len() / 2];
    Some((1000.0 / mid).clamp(0.0, 500.0))
}

pub(crate) fn low_1pct(deltas_ms: &VecDeque<f32>) -> Option<f32> {
    if deltas_ms.len() < 10 {
        return None;
    }
    let mut sorted: Vec<f32> = deltas_ms.iter().copied().collect();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let tail = (sorted.len() / 100).max(1);
    let worst_avg = sorted[..tail].iter().sum::<f32>() / tail as f32;
    (worst_avg > 0.1).then(|| (1000.0 / worst_avg).min(999.0))
}

/// Owns active ETW + DWM frame readers and tears them down cleanly on stop.
pub struct FpsReader {
    etw: Option<EtwSession>,
    prev_dwm: Option<(u64, Instant)>,
    last_tick: Instant,
    math: FrameMath,
}

impl FpsReader {
    pub fn open() -> Self {
        Self {
            etw: EtwSession::open(),
            prev_dwm: read_dwm_frames().map(|f| (f, Instant::now())),
            last_tick: Instant::now(),
            math: FrameMath::default(),
        }
    }

    pub fn sample(&mut self) -> FpsReading {
        let dt = self.last_tick.elapsed().as_secs_f32().max(0.05);
        self.last_tick = Instant::now();
        let raw_fg = foreground_pid();
        let fg_pid = if raw_fg == std::process::id() { 0 } else { raw_fg };
        if fg_pid != 0
            && let Some(etw) = &self.etw
            && let Some((pid, count, deltas)) = etw.take_active(fg_pid)
        {
            self.math.record_deltas(&deltas);
            let cur = median_fps(&deltas).unwrap_or_else(|| (count as f32 / dt).clamp(0.0, 500.0));
            let (fps, avg, low_1pct) = self.math.push_sample(cur);
            let name = (pid == fg_pid).then(foreground_exe_name).flatten();
            self.prev_dwm = read_dwm_frames().map(|f| (f, Instant::now()));
            return FpsReading { fps, avg, low_1pct, source: FpsSource::AppEtw, target_app: name };
        }
        let dwm_fps = self.sample_dwm();
        let (fps, avg, low_1pct) = self.math.push_sample(dwm_fps);
        FpsReading { fps, avg, low_1pct, source: FpsSource::Compositor, target_app: None }
    }

    fn sample_dwm(&mut self) -> f32 {
        let Some((cur, rate_hz)) = read_dwm_info() else { return 0.0 };
        let now = Instant::now();
        let fps = match self.prev_dwm {
            Some((prev, t0)) if now.duration_since(t0).as_millis() as u64 <= DWM_TIMEOUT_MS * 2 => {
                let s = now.duration_since(t0).as_secs_f32();
                if s > 0.05 && cur > prev { ((cur - prev) as f32 / s).clamp(0.0, 999.0) } else { rate_hz }
            }
            _ => rate_hz,
        };
        self.prev_dwm = Some((cur, now));
        fps
    }
}

fn read_dwm_frames() -> Option<u64> {
    read_dwm_info().map(|(c, _)| c)
}

fn read_dwm_info() -> Option<(u64, f32)> {
    let mut ti = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut ti).ok()? };
    let hz = if ti.rateCompose.uiDenominator > 0 {
        (ti.rateCompose.uiNumerator as f32 / ti.rateCompose.uiDenominator as f32).clamp(24.0, 360.0)
    } else {
        60.0
    };
    Some((ti.cFramesDisplayed, hz))
}

fn foreground_pid() -> u32 {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return 0;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

fn foreground_exe_name() -> Option<String> {
    let pid = foreground_pid();
    if pid == 0 {
        return None;
    }
    let path = crate::task_manager::sys::exe_path(pid)?;
    std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string())
}
