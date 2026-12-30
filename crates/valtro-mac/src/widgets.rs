//! macOS Focus/Pomodoro timer, quick countdowns, and disk free-space readout.

#[derive(Clone, Debug)]
pub struct MacWidgets {
    pub timer_total_sec: u32,
    pub timer_left_sec: u32,
    pub timer_running: bool,
    pub focus_mode: bool,
    pub disk_summary: String,
}

impl Default for MacWidgets {
    fn default() -> Self {
        Self {
            timer_total_sec: 25 * 60,
            timer_left_sec: 25 * 60,
            timer_running: false,
            focus_mode: true,
            disk_summary: "Macintosh HD: --".into(),
        }
    }
}

impl MacWidgets {
    pub fn start_minutes(&mut self, mins: u32, focus: bool) {
        self.timer_total_sec = mins * 60;
        self.timer_left_sec = mins * 60;
        self.timer_running = true;
        self.focus_mode = focus;
    }

    pub fn toggle_pause(&mut self) {
        if self.timer_left_sec > 0 {
            self.timer_running = !self.timer_running;
        }
    }

    pub fn reset(&mut self) {
        self.timer_running = false;
        self.timer_left_sec = self.timer_total_sec;
    }

    pub fn tick_1s(&mut self) {
        if self.timer_running {
            if self.timer_left_sec > 0 {
                self.timer_left_sec -= 1;
            }
            if self.timer_left_sec == 0 {
                self.timer_running = false;
            }
        }
    }

    pub fn formatted_timer(&self) -> String {
        format!("{:02}:{:02}", self.timer_left_sec / 60, self.timer_left_sec % 60)
    }
}

/// Parses `df -h /` output into `"<avail> free / <size>"`.
pub fn parse_df_root(out: &str) -> Option<String> {
    let line = out.lines().nth(1)?;
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() >= 4 {
        Some(format!("{} free / {}", cols[3], cols[1]))
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
pub fn poll_disk_root() -> String {
    std::process::Command::new("df")
        .args(["-h", "/"])
        .output()
        .ok()
        .and_then(|o| parse_df_root(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|| "Macintosh HD: --".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_counts_down_and_df_parses() {
        let mut w = MacWidgets::default();
        w.start_minutes(1, false);
        assert_eq!(w.formatted_timer(), "01:00");
        w.tick_1s();
        assert_eq!(w.formatted_timer(), "00:59");
        let df = "Filesystem Size Used Avail Capacity\n/dev/disk3s1s1 460Gi 10Gi 210Gi 5% /\n";
        assert_eq!(parse_df_root(df).as_deref(), Some("210Gi free / 460Gi"));
    }
}
