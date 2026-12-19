//! Sparkline history buffers and human-readable byte/rate formatting.

use std::collections::VecDeque;

use super::sampler::SystemSample;

pub const MIB: u64 = 1024 * 1024;
pub(super) const HISTORY: usize = 60;
/// Rates below this scale as if they were this (keeps idle sparklines flat).
pub(super) const RATE_FLOOR: f32 = 256.0 * 1024.0;

pub fn fmt_mem(bytes: u64) -> String {
    if bytes < 1024 * MIB {
        format!("{} MB", bytes / MIB)
    } else {
        format!("{:.1} GB", bytes as f64 / (1024 * MIB) as f64)
    }
}

pub fn fmt_rate(bps: u64) -> String {
    if bps < MIB {
        format!("{} KB/s", bps / 1024)
    } else if bps < 1024 * MIB {
        format!("{:.1} MB/s", bps as f64 / MIB as f64)
    } else {
        format!("{:.1} GB/s", bps as f64 / (1024 * MIB) as f64)
    }
}

/// The last 60 readings of one metric, for a sparkline.
#[derive(Default)]
pub struct History(VecDeque<f32>);

impl History {
    /// Adds a reading. The first one fills the whole history, so the graph
    /// spans its tile from the moment the panel opens.
    pub fn push(&mut self, v: f32) {
        if self.0.is_empty() {
            self.0.extend(std::iter::repeat_n(v, HISTORY - 1));
        }
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(v);
    }

    /// Points in 0..=1, scaled to the larger of the peak and `floor`.
    pub fn points(&self, floor: f32) -> Vec<f32> {
        let peak = self.0.iter().copied().fold(floor, f32::max);
        self.0.iter().map(|v| v / peak).collect()
    }
}

/// Rolling sparkline series for all five machine metric tiles.
#[derive(Default)]
pub(super) struct Histories {
    pub(super) cpu: History,
    pub(super) mem: History,
    pub(super) gpu: History,
    pub(super) disk: History,
    pub(super) net: History,
}

impl Histories {
    /// One step on every graph, for a timed reading only.
    pub(super) fn record(&mut self, s: &SystemSample) {
        if !s.reading {
            return;
        }
        self.cpu.push(s.cpu);
        let mem = if s.mem_total > 0 { s.mem_used as f32 * 100.0 / s.mem_total as f32 } else { 0.0 };
        self.mem.push(mem);
        self.gpu.push(s.gpu.unwrap_or(0.0));
        self.disk.push(s.disk_bps as f32);
        self.net.push(s.net_bps as f32);
    }
}
