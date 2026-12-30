//! Linux system telemetry (`/proc/meminfo`, `/sys/class/power_supply`).

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinuxVitals {
    pub battery_pct: Option<u8>,
    pub charging: bool,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
}

pub fn parse_meminfo(meminfo: &str) -> (f32, f32) {
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in meminfo.lines() {
        let kb = line.split(':').nth(1).and_then(|s| s.split_whitespace().next()).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
        if line.starts_with("MemTotal:") { total_kb = kb; }
        else if line.starts_with("MemAvailable:") { avail_kb = kb; }
    }
    let total_gb = total_kb as f32 / 1_048_576.0;
    let used_gb = total_kb.saturating_sub(avail_kb) as f32 / 1_048_576.0;
    (used_gb, total_gb)
}

#[cfg(target_os = "linux")]
pub fn poll_vitals() -> LinuxVitals {
    let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let (mem_used_gb, mem_total_gb) = parse_meminfo(&mem);
    let mut battery_pct = None;
    let mut charging = false;
    if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("BAT") {
                battery_pct = std::fs::read_to_string(e.path().join("capacity")).ok().and_then(|s| s.trim().parse::<u8>().ok());
                charging = std::fs::read_to_string(e.path().join("status")).ok().is_some_and(|s| s.trim() == "Charging");
                break;
            }
        }
    }
    LinuxVitals { battery_pct, charging, mem_used_gb, mem_total_gb }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_meminfo() {
        let m = "MemTotal:       16777216 kB\nMemAvailable:    8388608 kB\n";
        let (used, total) = parse_meminfo(m);
        assert!((used - 8.0).abs() < 0.01);
        assert!((total - 16.0).abs() < 0.01);
    }
}
