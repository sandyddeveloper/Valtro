//! macOS system telemetry: battery percentage/charging, RAM usage, and CPU load.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MacVitals {
    pub battery_pct: Option<u8>,
    pub charging: bool,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
}

/// Parses `pmset -g batt` output into `(percentage, charging)`.
pub fn parse_pmset_batt(out: &str) -> (Option<u8>, bool) {
    let charging = out.contains("AC Power") || out.contains("charging;") && !out.contains("discharging;");
    let pct = out
        .split(|c: char| !c.is_ascii_digit() && c != '%')
        .find_map(|tok| tok.strip_suffix('%').and_then(|n| n.parse::<u8>().ok()));
    (pct, charging)
}

/// Parses `vm_stat` page counts and `hw.memsize` bytes into `(used_gb, total_gb)`.
pub fn parse_vm_stat(vm_out: &str, total_bytes: u64) -> (f32, f32) {
    let total_gb = total_bytes as f32 / 1_073_741_824.0;
    let page_size = vm_out
        .lines()
        .next()
        .and_then(|l| l.split("page size of ").nth(1))
        .and_then(|r| r.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(16384);
    let mut active = 0u64;
    let mut wired = 0u64;
    let mut compressed = 0u64;
    for line in vm_out.lines() {
        let val = line.split(':').nth(1).and_then(|s| s.trim().trim_end_matches('.').parse::<u64>().ok()).unwrap_or(0);
        if line.starts_with("Pages active") { active = val; }
        else if line.starts_with("Pages wired down") { wired = val; }
        else if line.starts_with("Pages occupied by compressor") { compressed = val; }
    }
    let used_gb = ((active + wired + compressed) * page_size) as f32 / 1_073_741_824.0;
    (used_gb, total_gb)
}

#[cfg(target_os = "macos")]
pub fn poll_vitals() -> MacVitals {
    let batt = std::process::Command::new("pmset").args(["-g", "batt"]).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let (battery_pct, charging) = parse_pmset_batt(&batt);

    let total_bytes = std::process::Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok()).unwrap_or(0);
    let vm = std::process::Command::new("vm_stat").output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let (mem_used_gb, mem_total_gb) = parse_vm_stat(&vm, total_bytes);
    MacVitals { battery_pct, charging, mem_used_gb, mem_total_gb }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pmset_and_vm_stat_cleanly() {
        let sample = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=123) 87%; charging; 0:25 remaining present: true\n";
        assert_eq!(parse_pmset_batt(sample), (Some(87), true));

        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages active: 200000.\nPages wired down: 100000.\nPages occupied by compressor: 50000.\n";
        let (used, total) = parse_vm_stat(vm, 16 * 1_073_741_824);
        assert!(used > 5.0 && used < 6.0);
        assert!((total - 16.0).abs() < 0.01);
    }
}
