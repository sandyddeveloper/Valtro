//! Action dispatch for the macOS Dynamic Island (`MacIslandState`).

use crate::palette::PaletteCmd;
use crate::settings::{save_settings, save_todos};
use crate::ui::{MacAction, MacIslandState, MacTab};

/// Applies a user action to `MacIslandState` and triggers macOS side effects.
pub fn dispatch(st: &mut MacIslandState, action: MacAction) {
    match action {
        MacAction::Expand => st.size = valtro_core::geometry::SizeClass::Expanded,
        MacAction::Collapse => st.size = valtro_core::geometry::SizeClass::Idle,
        MacAction::SelectTab(tab) => {
            st.tab = tab;
            #[cfg(target_os = "macos")]
            if tab == MacTab::Tasks {
                st.procs = crate::tasks::poll_top_processes(6);
            }
        }
        MacAction::PlayPause => {
            #[cfg(target_os = "macos")]
            if let Some(t) = &st.track { crate::media::player_command(&t.app, "playpause"); }
        }
        MacAction::PrevTrack => {
            #[cfg(target_os = "macos")]
            if let Some(t) = &st.track { crate::media::player_command(&t.app, "previous track"); }
        }
        MacAction::NextTrack => {
            #[cfg(target_os = "macos")]
            if let Some(t) = &st.track { crate::media::player_command(&t.app, "next track"); }
        }
        MacAction::ToggleShuffle => {
            #[cfg(target_os = "macos")]
            if let Some(t) = &st.track { crate::media::player_command(&t.app, &format!("set shuffling to {}", !t.shuffling)); }
        }
        MacAction::ToggleRepeat => {
            #[cfg(target_os = "macos")]
            if let Some(t) = &st.track { crate::media::player_command(&t.app, &format!("set repeating to {}", !t.repeating)); }
        }
        MacAction::ToggleSearch => {
            if st.search_open && !st.search_query.trim().is_empty() {
                #[cfg(target_os = "macos")]
                crate::media::open_spotify_search(&st.search_query);
                st.search_open = false;
                st.search_query.clear();
            } else {
                st.search_open = !st.search_open;
            }
        }
        MacAction::OpenSpotify => {
            #[cfg(target_os = "macos")]
            crate::media::open_spotify_search("");
        }
        MacAction::RunPalette(cmd) => match cmd {
            PaletteCmd::MuteToggle => {
                st.muted = !st.muted;
                #[cfg(target_os = "macos")]
                crate::audio::set_output_muted(st.muted);
            }
            PaletteCmd::StartFocus => {
                st.widgets.start_minutes(25, true);
                st.tab = MacTab::Widgets;
            }
            PaletteCmd::OpenSettings => st.tab = MacTab::Settings,
            #[cfg(target_os = "macos")]
            other => crate::palette::run_system_command(other),
            #[cfg(not(target_os = "macos"))]
            _ => {}
        },
        MacAction::CalPrev => {
            if st.cal_month == 1 { st.cal_year -= 1; st.cal_month = 12; } else { st.cal_month -= 1; }
        }
        MacAction::CalNext => {
            if st.cal_month == 12 { st.cal_year += 1; st.cal_month = 1; } else { st.cal_month += 1; }
        }
        MacAction::TimerToggle => st.widgets.toggle_pause(),
        MacAction::TimerReset => st.widgets.reset(),
        MacAction::TimerPreset(m) => st.widgets.start_minutes(m, m == 25),
        MacAction::ToggleSecrets => st.clipboard.reveal_secrets = !st.clipboard.reveal_secrets,
        MacAction::CopyClip(_i) => {
            #[cfg(target_os = "macos")]
            if let Some(entry) = st.clipboard.items.get(_i) {
                crate::clipboard::write_system_clipboard(&entry.text);
            }
        }
        MacAction::KillPid(pid) => {
            #[cfg(target_os = "macos")]
            crate::tasks::kill_pid(pid);
            st.procs.retain(|p| p.pid != pid);
        }
        MacAction::VolDown => {
            st.volume = (st.volume - 0.1).max(0.0);
            #[cfg(target_os = "macos")]
            crate::audio::set_output_volume(st.volume);
        }
        MacAction::VolUp => {
            st.volume = (st.volume + 0.1).min(1.0);
            #[cfg(target_os = "macos")]
            crate::audio::set_output_volume(st.volume);
        }
        MacAction::ToggleMute => {
            st.muted = !st.muted;
            #[cfg(target_os = "macos")]
            crate::audio::set_output_muted(st.muted);
        }
        MacAction::ToggleTodo(i) => {
            if let Some(item) = st.todos.get_mut(i) {
                item.done = !item.done;
                save_todos(&st.todos);
            }
        }
        MacAction::ToggleHoverOpen => {
            st.settings.hover_to_open = !st.settings.hover_to_open;
            save_settings(&st.settings);
        }
        MacAction::ToggleAutostart => {
            st.settings.autostart = !st.settings.autostart;
            #[cfg(target_os = "macos")]
            if st.settings.autostart {
                let _ = crate::launch::install_launch_agent();
            }
            save_settings(&st.settings);
        }
        MacAction::Toggle24h => {
            st.settings.use_24h = !st.settings.use_24h;
            save_settings(&st.settings);
        }
        MacAction::ToggleNewYearBanner => {
            st.settings.new_year_banner = !st.settings.new_year_banner;
            save_settings(&st.settings);
        }
        MacAction::TogglePinNote(i) => {
            if let Some(n) = st.notes.get_mut(i) {
                n.pinned = !n.pinned;
                crate::notes::save_notes(&st.notes);
            }
        }
        MacAction::SetSoundscape(kind) => {
            st.ambient.soundscape = kind;
            #[cfg(target_os = "macos")]
            crate::ambient::apply_soundscape(kind);
        }
        MacAction::ToggleEyeCare => st.ambient.eyecare_on = !st.ambient.eyecare_on,
        MacAction::NextWallpaper => {
            #[cfg(target_os = "macos")]
            let _ = crate::wallpaper::fetch_daily_wallpaper();
        }
        MacAction::ToggleDock => {
            st.settings.dock_enabled = !st.settings.dock_enabled;
            save_settings(&st.settings);
        }
        MacAction::ToggleWheel => {
            st.settings.wheel_enabled = !st.settings.wheel_enabled;
            save_settings(&st.settings);
        }
        MacAction::ToggleSticky => {
            st.settings.sticky_enabled = !st.settings.sticky_enabled;
            save_settings(&st.settings);
        }
    }
}
