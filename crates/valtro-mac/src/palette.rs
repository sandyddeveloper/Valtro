//! macOS Command Palette (`>`) & Quick App/System Launcher.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaletteCmd {
    LockScreen,
    SleepMac,
    EmptyTrash,
    RestartFinder,
    ToggleDarkMode,
    MuteToggle,
    StartFocus,
    OpenActivityMonitor,
    OpenSettings,
    QuitValtro,
}

#[derive(Clone, Copy, Debug)]
pub struct PaletteItem {
    pub title: &'static str,
    pub category: &'static str,
    pub cmd: PaletteCmd,
}

pub const COMMANDS: &[PaletteItem] = &[
    PaletteItem { title: "Lock Screen", category: "System", cmd: PaletteCmd::LockScreen },
    PaletteItem { title: "Sleep Mac", category: "Power", cmd: PaletteCmd::SleepMac },
    PaletteItem { title: "Empty Trash", category: "System", cmd: PaletteCmd::EmptyTrash },
    PaletteItem { title: "Restart Finder", category: "System", cmd: PaletteCmd::RestartFinder },
    PaletteItem { title: "Toggle Dark Mode", category: "Appearance", cmd: PaletteCmd::ToggleDarkMode },
    PaletteItem { title: "Mute / Unmute Audio", category: "Audio", cmd: PaletteCmd::MuteToggle },
    PaletteItem { title: "Start 25m Focus", category: "Focus", cmd: PaletteCmd::StartFocus },
    PaletteItem { title: "Open Activity Monitor", category: "Apps", cmd: PaletteCmd::OpenActivityMonitor },
    PaletteItem { title: "Open Settings", category: "Valtro", cmd: PaletteCmd::OpenSettings },
    PaletteItem { title: "Quit Valtro", category: "Valtro", cmd: PaletteCmd::QuitValtro },
];

pub fn filter_commands(query: &str) -> Vec<PaletteItem> {
    let q = query.trim().trim_start_matches('>').trim().to_ascii_lowercase();
    if q.is_empty() {
        return COMMANDS.to_vec();
    }
    COMMANDS
        .iter()
        .copied()
        .filter(|c| c.title.to_ascii_lowercase().contains(&q) || c.category.to_ascii_lowercase().contains(&q))
        .collect()
}

#[cfg(target_os = "macos")]
pub fn run_system_command(cmd: PaletteCmd) {
    match cmd {
        PaletteCmd::LockScreen => {
            let _ = std::process::Command::new("pmset").arg("displaysleepnow").spawn();
        }
        PaletteCmd::SleepMac => {
            let _ = std::process::Command::new("pmset").arg("sleepnow").spawn();
        }
        PaletteCmd::EmptyTrash => {
            let _ = std::process::Command::new("osascript").args(["-e", "tell application \"Finder\" to empty trash"]).spawn();
        }
        PaletteCmd::RestartFinder => {
            let _ = std::process::Command::new("killall").arg("Finder").spawn();
        }
        PaletteCmd::ToggleDarkMode => {
            let _ = std::process::Command::new("osascript")
                .args(["-e", "tell app \"System Events\" to tell appearance preferences to set dark mode to not dark mode"])
                .spawn();
        }
        PaletteCmd::OpenActivityMonitor => {
            let _ = std::process::Command::new("open").args(["-a", "Activity Monitor"]).spawn();
        }
        PaletteCmd::QuitValtro => std::process::exit(0),
        PaletteCmd::MuteToggle | PaletteCmd::StartFocus | PaletteCmd::OpenSettings => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_palette_filters_with_or_without_prefix() {
        let hits = filter_commands(">finder");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].cmd, PaletteCmd::RestartFinder);
        assert_eq!(filter_commands("").len(), COMMANDS.len());
    }
}
