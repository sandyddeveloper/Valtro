//! Linux Command Palette (`loginctl`, `systemctl`, `gsettings`, `xdg-open`).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinuxCmd {
    LockScreen,
    Suspend,
    ToggleDarkMode,
    MuteToggle,
    StartFocus,
    OpenSystemMonitor,
    QuitValtro,
}

pub const COMMANDS: &[(&str, LinuxCmd)] = &[
    ("Lock Screen", LinuxCmd::LockScreen),
    ("Suspend PC", LinuxCmd::Suspend),
    ("Toggle Dark Mode", LinuxCmd::ToggleDarkMode),
    ("Mute / Unmute Audio", LinuxCmd::MuteToggle),
    ("Start 25m Focus", LinuxCmd::StartFocus),
    ("Open System Monitor", LinuxCmd::OpenSystemMonitor),
    ("Quit Valtro", LinuxCmd::QuitValtro),
];

pub fn filter_commands(q: &str) -> Vec<(&'static str, LinuxCmd)> {
    let s = q.trim().trim_start_matches('>').trim().to_ascii_lowercase();
    COMMANDS.iter().copied().filter(|(t, _)| s.is_empty() || t.to_ascii_lowercase().contains(&s)).collect()
}

#[cfg(target_os = "linux")]
pub fn run_system_cmd(cmd: LinuxCmd) {
    match cmd {
        LinuxCmd::LockScreen => { let _ = std::process::Command::new("loginctl").arg("lock-session").spawn(); }
        LinuxCmd::Suspend => { let _ = std::process::Command::new("systemctl").arg("suspend").spawn(); }
        LinuxCmd::ToggleDarkMode => {
            let _ = std::process::Command::new("gsettings").args(["set", "org.gnome.desktop.interface", "color-scheme", "prefer-dark"]).spawn();
        }
        LinuxCmd::OpenSystemMonitor => { let _ = std::process::Command::new("gnome-system-monitor").spawn(); }
        LinuxCmd::QuitValtro => std::process::exit(0),
        LinuxCmd::MuteToggle | LinuxCmd::StartFocus => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_linux_commands() {
        assert_eq!(filter_commands(">lock").len(), 1);
    }
}
