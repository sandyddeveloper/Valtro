//! Pure calculations for the task manager.

use std::collections::HashMap;

use crate::config::SortBy;

/// Unique runtime identity for a Windows process, distinguishing reused PIDs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProcId {
    pub pid: u32,
    pub create_time: u64,
}

/// Raw process sample snapshot collected from the OS.
#[derive(Clone, Debug)]
pub struct ProcRaw {
    pub id: ProcId,
    pub image: String,
    pub cpu_100ns: u64,
    pub private_ws: u64,
}

/// Grouped application row displayed in the task manager list.
#[derive(Clone, Debug)]
pub struct AppRow {
    /// Lowercase image name; the grouping key.
    pub key: String,
    pub display: String,
    pub exe_path: Option<String>,
    pub procs: Vec<ProcId>,
    /// 0..100, share of the whole machine.
    pub cpu: f32,
    pub mem: u64,
    pub protected: bool,
    /// At least one process runs elevated (we can't end it without admin).
    pub admin: bool,
}

impl AppRow {
    fn new(key: String, image: &str) -> Self {
        Self {
            display: display_fallback(image),
            key,
            exe_path: None,
            procs: Vec::new(),
            cpu: 0.0,
            mem: 0,
            protected: false,
            admin: false,
        }
    }

    fn accumulate(&mut self, id: ProcId, cpu: f32, mem: u64, protected: bool) {
        self.procs.push(id);
        self.cpu = (self.cpu + cpu).min(100.0);
        self.mem += mem;
        self.protected |= protected;
    }

    /// Best match rank across display name and image key.
    pub fn match_rank(&self, typed: &str) -> Option<u8> {
        [match_score(&self.display, typed), match_score(&self.key, typed)]
            .into_iter()
            .flatten()
            .min()
    }
}

/// Share of the whole machine (0..100) a process used between two samples.
pub fn cpu_percent(prev: u64, cur: u64, elapsed_100ns: u64, cpus: u32) -> f32 {
    if cur < prev || elapsed_100ns == 0 || cpus == 0 {
        return 0.0;
    }
    let pct = (cur - prev) as f64 * 100.0 / (elapsed_100ns as f64 * cpus as f64);
    pct.min(100.0) as f32
}

/// Groups processes by lowercase image name; CPU from the previous sample's
/// counters (a process absent from `prev` contributes 0 on its first sample).
pub fn group(prev: &HashMap<ProcId, u64>, cur: &[ProcRaw], elapsed_100ns: u64, cpus: u32) -> Vec<AppRow> {
    let mut by_key: HashMap<String, AppRow> = HashMap::new();
    for p in cur {
        let key = p.image.to_lowercase();
        let cpu = prev
            .get(&p.id)
            .map_or(0.0, |&before| cpu_percent(before, p.cpu_100ns, elapsed_100ns, cpus));
        let protected = is_protected(&key) || p.id.pid == 0 || p.id.pid == 4;
        let row = by_key.entry(key.clone()).or_insert_with(|| AppRow::new(key, &p.image));
        row.accumulate(p.id, cpu, p.private_ws, protected);
    }
    by_key.into_values().collect()
}

/// The image name without a trailing `.exe`, used until a FileDescription is known.
pub fn display_fallback(image: &str) -> String {
    let lower = image.to_ascii_lowercase();
    match lower.strip_suffix(".exe") {
        Some(_) => image[..image.len() - 4].to_string(),
        None => image.to_string(),
    }
}

/// How well `name` matches what was typed: 0 from its start, 1 from the
/// start of one of its words, 2 anywhere, 3 its letters in order; None: not
/// at all (#22).
pub fn match_score(name: &str, typed: &str) -> Option<u8> {
    let (name, q) = (name.to_lowercase(), typed.trim().to_lowercase());
    if q.is_empty() {
        return None;
    }
    if name.starts_with(&q) {
        return Some(0);
    }
    if name.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
        return Some(1);
    }
    if name.contains(&q) {
        return Some(2);
    }
    let mut rest = name.chars();
    q.chars().filter(|c| !c.is_whitespace()).all(|c| rest.any(|n| n == c)).then_some(3)
}

/// Of every app, the `n` that match what was typed best (by name or
/// program); equal matches, the bigger first.
pub fn find_rows(rows: Vec<AppRow>, typed: &str, n: usize) -> Vec<AppRow> {
    let mut found: Vec<(u8, AppRow)> = rows
        .into_iter()
        .filter_map(|r| Some((r.match_rank(typed)?, r)))
        .collect();
    found.sort_by(|(a, x), (b, y)| a.cmp(b).then(y.mem.cmp(&x.mem)).then_with(|| x.key.cmp(&y.key)));
    found.into_iter().map(|(_, r)| r).take(n).collect()
}

pub fn top_n(mut rows: Vec<AppRow>, sort: SortBy, n: usize) -> Vec<AppRow> {
    rows.sort_by(|a, b| {
        let primary = match sort {
            SortBy::Cpu => b.cpu.total_cmp(&a.cpu),
            SortBy::Memory => std::cmp::Ordering::Equal,
        };
        primary.then(b.mem.cmp(&a.mem)).then_with(|| a.key.cmp(&b.key))
    });
    rows.truncate(n);
    rows
}

const PROTECTED: [&str; 13] = [
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "memcompression",
    "memory compression",
    "dwm.exe",
    "fontdrvhost.exe",
    "pixelperch.exe",
];

pub fn is_protected(image: &str) -> bool {
    let lower = image.to_lowercase();
    PROTECTED.contains(&lower.as_str())
}

/// Engine instance name -> its engine type (`..._engtype_3D` -> `3D`).
fn engine_type(instance: &str) -> Option<&str> {
    instance.rsplit_once("_engtype_").map(|(_, t)| t).filter(|t| !t.trim().is_empty())
}

/// Sum processes sharing an engine, then take the busiest engine.
/// An idle engine gives zero. No usable counters gives None.
pub fn gpu_percent(instances: &[(String, f64)]) -> Option<f32> {
    let mut engines = HashMap::new();
    for (name, v) in instances {
        if !v.is_finite() || *v < 0.0 {
            continue;
        }
        if let Some(t) = engine_type(name) {
            let engine = name.split_once("_phys_").map(|(_, tail)| tail);
            *engines.entry((adapter(name), engine.unwrap_or(t))).or_insert(0.0) += v;
        }
    }
    let busiest = engines.values().copied().reduce(f64::max)?;
    Some(busiest.min(100.0) as f32)
}

/// Whether any engine on the adapter with this LUID low part is doing work.
pub fn luid_busy(instances: &[(String, f64)], luid_low: u32) -> bool {
    instances.iter().any(|(name, v)| {
        v.is_finite()
            && *v > 0.0
            && engine_type(name).is_some()
            && adapter(name).is_some_and(|(_, low)| low == luid_low)
    })
}

fn adapter(name: &str) -> Option<(u32, u32)> {
    let hex = |s: &str| {
        let digits = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
        u32::from_str_radix(digits, 16).ok()
    };
    let mut fields = name.split_once("_luid_")?.1.split('_');
    Some((hex(fields.next()?)?, hex(fields.next()?)?))
}
