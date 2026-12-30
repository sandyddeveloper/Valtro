//! Command Palette: fuzzy-matched Valtro & Windows quick actions inside Search.

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND};
use windows::core::PCWSTR;

use super::{Found, Target, score};
use crate::controls::audio::Audio;
use crate::events::AppEvent;
use crate::panels::{Ctx, PanelId};
use crate::settings::edit::save_key;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteCmd {
    LockPc,
    SleepPc,
    EmptyRecycleBin,
    RestartExplorer,
    ToggleDockAutoHide,
    StartFocus25,
    ToggleMicMute,
    OpenNotes,
    ToggleWheel,
    ToggleNewYear,
    OpenSettings,
}

struct CmdEntry {
    cmd: PaletteCmd,
    name: &'static str,
    detail: &'static str,
    aliases: &'static str,
    glyph: char,
}

const COMMANDS: &[CmdEntry] = &[
    CmdEntry { cmd: PaletteCmd::LockPc, name: k!("Lock PC"), detail: "Win+L", aliases: "lock workstation screen", glyph: '\u{E72E}' },
    CmdEntry { cmd: PaletteCmd::SleepPc, name: k!("Sleep PC"), detail: k!("Power"), aliases: "sleep suspend hibernate", glyph: '\u{E708}' },
    CmdEntry { cmd: PaletteCmd::EmptyRecycleBin, name: k!("Empty Recycle Bin"), detail: k!("System"), aliases: "trash bin clean delete", glyph: '\u{E74D}' },
    CmdEntry { cmd: PaletteCmd::RestartExplorer, name: k!("Restart Explorer"), detail: k!("System"), aliases: "explorer taskbar reload", glyph: '\u{E72C}' },
    CmdEntry { cmd: PaletteCmd::ToggleDockAutoHide, name: k!("Toggle Dock Auto-Hide"), detail: k!("Taskbar"), aliases: "autohide dock hide taskbar", glyph: '\u{E75B}' },
    CmdEntry { cmd: PaletteCmd::StartFocus25, name: k!("Start 25m Focus"), detail: k!("Focus"), aliases: "pomodoro focus timer 25", glyph: '\u{E916}' },
    CmdEntry { cmd: PaletteCmd::ToggleMicMute, name: k!("Mute / Unmute Mic"), detail: k!("Audio"), aliases: "mic microphone mute audio", glyph: '\u{E720}' },
    CmdEntry { cmd: PaletteCmd::OpenNotes, name: k!("Open Notes"), detail: k!("Notes"), aliases: "notes sticky folders", glyph: '\u{E70B}' },
    CmdEntry { cmd: PaletteCmd::ToggleWheel, name: k!("Toggle Widget Wheel"), detail: "Alt+S", aliases: "wheel sidebar widgets", glyph: '\u{E8F9}' },
    CmdEntry { cmd: PaletteCmd::ToggleNewYear, name: k!("Toggle New Year Countdown"), detail: k!("Seasonal"), aliases: "new year 2027 countdown confetti", glyph: '\u{E734}' },
    CmdEntry { cmd: PaletteCmd::OpenSettings, name: k!("Open Settings"), detail: "Valtro", aliases: "settings preferences config", glyph: '\u{E713}' },
];

pub fn glyph_of(cmd: PaletteCmd) -> char {
    COMMANDS.iter().find(|c| c.cmd == cmd).map_or('\u{E756}', |c| c.glyph)
}

pub fn rank_commands(query: &str) -> Vec<(u32, Found)> {
    let q = query.trim();
    let command_mode = q.starts_with('>');
    let term = q.strip_prefix('>').unwrap_or(q).trim();
    if command_mode && term.is_empty() {
        return COMMANDS
            .iter()
            .enumerate()
            .map(|(i, c)| (i as u32, Found { name: c.name.into(), detail: c.detail.into(), target: Target::Command(c.cmd) }))
            .collect();
    }
    COMMANDS
        .iter()
        .filter_map(|c| {
            let s = score(crate::i18n::tr(c.name), term)
                .into_iter()
                .chain(score(c.name, term))
                .chain(command_mode.then(|| score(c.aliases, term).map(|v| v + 8)).flatten())
                .min()?;
            if !command_mode && s > 10 && term.len() < 6 {
                return None;
            }
            let boost = if command_mode { 0 } else { 4 };
            Some((s + boost, Found { name: c.name.into(), detail: c.detail.into(), target: Target::Command(c.cmd) }))
        })
        .collect()
}

pub fn execute(cmd: PaletteCmd, ctx: &Ctx) -> bool {
    match cmd {
        PaletteCmd::LockPc => Command::new("rundll32.exe")
            .args(["user32.dll,LockWorkStation"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok(),
        PaletteCmd::SleepPc => Command::new("rundll32.exe")
            .args(["powrprof.dll,SetSuspendState", "0,1,0"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok(),
        PaletteCmd::EmptyRecycleBin => {
            let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
            unsafe { SHEmptyRecycleBinW(Some(ctx.hwnd), PCWSTR::null(), flags).is_ok() }
        }
        PaletteCmd::RestartExplorer => Command::new("cmd")
            .args(["/C", "taskkill /f /im explorer.exe && start explorer.exe"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok(),
        PaletteCmd::ToggleDockAutoHide => {
            let next = !ctx.cfg.taskbar.autohide;
            let _ = save_key("taskbar", "autohide", if next { "true" } else { "false" });
            ctx.tx.send(AppEvent::ConfigChanged);
            true
        }
        PaletteCmd::StartFocus25 => {
            ctx.tx.send(AppEvent::OpenTab(PanelId::Widgets));
            true
        }
        PaletteCmd::ToggleMicMute => {
            if let Ok(ep) = Audio::new() {
                let muted = ep.mic_muted().unwrap_or(false);
                let _ = ep.set_mic_mute(!muted);
                true
            } else {
                false
            }
        }
        PaletteCmd::OpenNotes => {
            crate::notes::desktop_modal::open();
            true
        }
        PaletteCmd::ToggleWheel => {
            crate::sidebar::toggle();
            true
        }
        PaletteCmd::ToggleNewYear => {
            crate::widgets::new_year::toggle_force();
            true
        }
        PaletteCmd::OpenSettings => {
            crate::settings::window::open(ctx.dev);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_palette_lists_all_on_gt_and_matches_fuzzy_queries() {
        assert_eq!(rank_commands(">").len(), COMMANDS.len());
        let locked = rank_commands("lock pc");
        assert!(locked.iter().any(|(_, f)| matches!(f.target, Target::Command(PaletteCmd::LockPc))));
        let ny = rank_commands("new year");
        assert!(ny.iter().any(|(_, f)| matches!(f.target, Target::Command(PaletteCmd::ToggleNewYear))));
    }
}
