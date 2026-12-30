//! macOS Top Processes (Task Manager) via `ps`.

#[derive(Clone, Debug, PartialEq)]
pub struct MacProc {
    pub pid: u32,
    pub cpu_pct: f32,
    pub mem_mb: u32,
    pub name: String,
}

/// Parses `ps -axo pid=,pcpu=,rss=,comm= -r` lines into top processes.
pub fn parse_ps_lines(out: &str, limit: usize) -> Vec<MacProc> {
    out.lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace();
            let pid = it.next()?.parse::<u32>().ok()?;
            let cpu_pct = it.next()?.parse::<f32>().ok()?;
            let rss_kb = it.next()?.parse::<u32>().ok()?;
            let raw_cmd = it.collect::<Vec<_>>().join(" ");
            let name = raw_cmd.rsplit('/').next().unwrap_or(&raw_cmd).to_string();
            if name.is_empty() {
                return None;
            }
            Some(MacProc { pid, cpu_pct, mem_mb: rss_kb / 1024, name })
        })
        .take(limit)
        .collect()
}

#[cfg(target_os = "macos")]
pub fn poll_top_processes(limit: usize) -> Vec<MacProc> {
    let out = std::process::Command::new("ps")
        .args(["-axo", "pid=,pcpu=,rss=,comm=", "-r"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    parse_ps_lines(&out, limit)
}

#[cfg(target_os = "macos")]
pub fn kill_pid(pid: u32) {
    let _ = std::process::Command::new("kill").args(["-TERM", &pid.to_string()]).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ps_top_processes() {
        let sample = "  123  14.2 524288 /Applications/Spotify.app/Contents/MacOS/Spotify\n   45   1.0  65536 /usr/sbin/syslogd\n";
        let procs = parse_ps_lines(sample, 5);
        assert_eq!(procs.len(), 2);
        assert_eq!(procs[0].name, "Spotify");
        assert_eq!(procs[0].mem_mb, 512);
    }
}
