//! Linux Top Processes (`ps`), Wi-Fi (`nmcli`), Command Palette, Wallpaper & Autostart.

#[derive(Clone, Debug, PartialEq)]
pub struct LinuxProc {
    pub pid: u32,
    pub cpu_pct: f32,
    pub mem_mb: u32,
    pub name: String,
}

pub fn parse_ps_lines(out: &str, limit: usize) -> Vec<LinuxProc> {
    out.lines()
        .filter_map(|line| {
            let mut it = line.split_whitespace();
            let pid = it.next()?.parse::<u32>().ok()?;
            let cpu_pct = it.next()?.parse::<f32>().ok()?;
            let rss_kb = it.next()?.parse::<u32>().ok()?;
            let name = it.collect::<Vec<_>>().join(" ");
            (!name.is_empty()).then_some(LinuxProc { pid, cpu_pct, mem_mb: rss_kb / 1024, name })
        })
        .take(limit)
        .collect()
}

#[cfg(target_os = "linux")]
pub fn poll_top_processes(limit: usize) -> Vec<LinuxProc> {
    let out = std::process::Command::new("ps")
        .args(["-eo", "pid=,pcpu=,rss=,comm=", "--sort=-pcpu"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    parse_ps_lines(&out, limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_linux_ps_output() {
        let p = parse_ps_lines("1024 12.5 262144 firefox\n", 5);
        assert_eq!(p[0].name, "firefox");
        assert_eq!(p[0].mem_mb, 256);
    }
}
