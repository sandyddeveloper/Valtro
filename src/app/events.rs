//! AppEvent dispatch and system/display/hotkey Win32 messages.

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_SETDESKWALLPAPER, SPI_SETWORKAREA, SetTimer, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_LBUTTONUP,
    WM_RBUTTONUP, WM_SETTINGCHANGE,
};

use crate::config;
use crate::events::{AppEvent, WM_APP_ANIM_DONE, WM_APP_FRAME, WM_APP_PICKER, WM_APP_PREVIEW, WM_APP_TRAY};
use crate::log;
use crate::popups::{self as popup, PopupKind, sources};
use crate::preview::Signal;
use crate::render::snow::WinterSnow;
use crate::taskbar;
use crate::tools::picker;
use crate::window::hotkeys::Job;

use super::App;
use super::constants::{ACCENT_WAIT_MS, AREA_AGAIN_MS, CLIP_SETTLE_MS, SHOT_WAIT_MS, TIMER_ACCENT, TIMER_AREA, TIMER_CLIP, TIMER_SHOT, WM_INPUT, WM_POWERBROADCAST};

impl App {
    pub fn on_event(&mut self, e: AppEvent) {
        taskbar::on_event(&e);
        if self.handle_suite_event(&e) {
            return;
        }
        match &e {
            AppEvent::Privacy(snap) => self.privacy = snap.clone(),
            AppEvent::MicMuted(m) => self.privacy.mic_muted = *m,
            _ => {}
        }
        if matches!(e, AppEvent::Volume { .. } | AppEvent::MicMuted(_) | AppEvent::Privacy(_) | AppEvent::Brightness(_)) {
            self.route_to_panels(&e);
        }
        match e {
            AppEvent::ConfigChanged => {
                self.reload_config();
                if !self.cfg.current.sounds.repeat_until_off && crate::sound::any_ringing() {
                    crate::sound::stop_all();
                }
            }
            AppEvent::WorkArea => {
                self.follow_work_area();
                unsafe { SetTimer(Some(self.hwnd()), TIMER_AREA, AREA_AGAIN_MS, None); }
            }
            AppEvent::Run(cmd) => self.run_tray(cmd),
            AppEvent::OpenControls => self.open_controls(),
            AppEvent::OpenTab(pid) => { self.show_tab(pid); }
            AppEvent::ShowWhatsNew => {
                crate::update::whats_new::open(None);
                crate::update::fetch_notes_if_missing(env!("CARGO_PKG_VERSION"), &self.tx);
            }
            AppEvent::ReleaseNotes(entry) => crate::update::whats_new::on_remote_release(entry),
            AppEvent::CloseIsland => self.collapse(),
            AppEvent::Tool(n) => {
                self.on_tool(&n);
                self.route_to_panels(&AppEvent::Tool(n));
            }
            AppEvent::Shelf(n) => {
                self.on_shelf(&n);
                self.route_to_panels(&AppEvent::Shelf(n));
            }
            AppEvent::DockDrop { files, phone } => self.on_dock_drop(files, phone),
            AppEvent::Screenshot { whole } => {
                self.collapse();
                self.shot_whole = whole;
                unsafe { SetTimer(Some(self.hwnd()), TIMER_SHOT, SHOT_WAIT_MS, None); }
            }
            AppEvent::Preview(n) => {
                if let Some(p) = &mut self.preview {
                    p.on_news(n, &self.dev, self.cfg.current.active_theme());
                }
            }
            AppEvent::WallpaperColours => self.on_wallpaper_colours(),
            AppEvent::AppIcon { aumid, size, pixels } => {
                crate::ui::app_icons::add(&self.dev, aumid, size, &pixels);
                self.redraw();
            }
            AppEvent::Update(s) => self.on_update(s),
            AppEvent::Identity(ref how) => {
                self.on_identity(how);
                self.route_to_panels(&e);
            }
            AppEvent::ConfigError(e) => {
                log::debug(&format!("config.toml: {e}"));
                self.push_popup(PopupKind::Error(e.to_string()));
            }
            AppEvent::AudioDeviceChanged => self.sources.rebind_audio(),
            AppEvent::Volume { level, muted, popup: true } if self.cfg.current.popups.volume => self.push_popup(PopupKind::Volume { level, muted }),
            AppEvent::MicMuted(m) => {
                self.privacy.mic_muted = m;
                self.sync_meeting_state();
                if self.cfg.current.popups.mic {
                    self.push_popup(PopupKind::Mic(m));
                }
                if self.size != crate::layout::SizeClass::Expanded && self.privacy_active() {
                    self.redraw();
                }
            }
            AppEvent::Privacy(snap) => {
                self.privacy = snap;
                self.sync_meeting_state();
                if !self.rest_changed() && self.size != crate::layout::SizeClass::Expanded {
                    self.redraw();
                }
                self.refresh_rest();
            }
            AppEvent::FocusLogged { day, ms } => {
                self.route_to_panels(&AppEvent::FocusLogged { day, ms });
            }
            AppEvent::CapsLock(on) if self.cfg.current.popups.caps_lock => self.push_popup(PopupKind::Caps(on)),
            AppEvent::Brightness(b) if self.cfg.current.popups.brightness => self.push_popup(PopupKind::Brightness(b)),
            AppEvent::BluetoothConnected { name, battery } if self.cfg.current.popups.bluetooth => self.push_popup(PopupKind::Bluetooth { name, battery }),
            AppEvent::BluetoothDisconnected { name } if self.cfg.current.popups.bluetooth_gone => self.push_popup(PopupKind::BluetoothGone { name }),
            AppEvent::WifiChanged { name, connected } => {
                if connected && self.sources.daily_from.is_some() {
                    self.tx.send(AppEvent::DailyWallpaper);
                }
                if self.cfg.current.popups.wifi {
                    self.push_popup(PopupKind::Wifi { name, connected });
                }
            }
            AppEvent::Weather { ref answer, .. } => {
                if let Ok(report) = answer {
                    WinterSnow::sync_weather(report.sky, report.is_day, report.now);
                    crate::sound::ambient::sync_weather_sky(&format!("{:?}", report.sky));
                    self.redraw();
                }
                self.route_to_panels(&e);
            }
            AppEvent::Wallpaper(ref n) => {
                if matches!(n, crate::wallpaper::News::Changed(Ok(())) | crate::wallpaper::News::Daily(Ok(()))) {
                    self.look_at_wallpaper(true);
                }
                self.route_to_panels(&e);
            }
            AppEvent::Media(_) | AppEvent::Lyrics { .. } | AppEvent::TimerEnded(_) | AppEvent::ReminderDue
            | AppEvent::SnoozeReminder { .. } | AppEvent::CalendarsChanged | AppEvent::EventSoon { .. } | AppEvent::DailyWallpaper | AppEvent::Search(_)
            | AppEvent::TaskSample(_) | AppEvent::VitalsSample(_) | AppEvent::ClipboardChanged | AppEvent::Notifications(_) | AppEvent::NotificationAccess(_) | AppEvent::Controls(_) => {
                self.route_to_panels(&e);
            }
            AppEvent::Phone(ref news) => {
                if let crate::phone::PhoneNews::FileReceived { path, .. } = news {
                    let shelf_path = config::data_dir().join("shelf.json");
                    let cur: crate::shelf::Shelf = crate::kept::load(&shelf_path);
                    let (next_items, _) = crate::shelf::with(&cur.items, &[path.clone()]);
                    let _ = crate::kept::save(&shelf_path, &crate::shelf::Shelf { items: next_items, moves: cur.moves });
                }
                self.route_to_panels(&e);
                self.redraw();
            }
            AppEvent::NotesChanged => {
                self.route_to_panels(&e);
                self.redraw();
            }
            AppEvent::TodoChanged => {
                let cfg = &self.cfg.current;
                crate::todo::sticky::sync(cfg, &self.dev, &self.tx, self.monitor.clone(), self.target_rect);
                self.route_to_panels(&e);
                self.redraw();
            }
            AppEvent::TodoReminderDue => {
                let file = config::data_dir().join("todos.json");
                let due = crate::todo::remind::take_due_from(&file, crate::calendar::remind::now());
                for (_, what, when) in due {
                    self.push_popup(PopupKind::Reminder { what, when });
                }
                self.route_to_panels(&e);
            }
            AppEvent::Volume { .. } | AppEvent::CapsLock(_) | AppEvent::Brightness(_)
            | AppEvent::BluetoothConnected { .. } | AppEvent::BluetoothDisconnected { .. } | AppEvent::TrayChanged
            | AppEvent::DownloadHud(_) | AppEvent::NetPing(_) | AppEvent::PublicIp(_) | AppEvent::NetNotice(_)
            | AppEvent::Markets(_) | AppEvent::BtGrid(_) | AppEvent::BtGridNotice(_) | AppEvent::DevPorts(_)
            | AppEvent::GitHubCi(_) | AppEvent::PickedColor(..) | AppEvent::EyeView(_) | AppEvent::EyeAction(_) | AppEvent::SidebarMerged => {}
        }
    }

    pub(super) fn handle_system_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SETTINGCHANGE => {
                self.set_island_theme();
                if colours_changed(lparam) {
                    if self.cfg.current.general.windows_accent {
                        unsafe { SetTimer(Some(self.hwnd()), TIMER_ACCENT, ACCENT_WAIT_MS, None); }
                    } else {
                        config::accent::set(None);
                    }
                }
                if wparam.0 == SPI_SETDESKWALLPAPER.0 as usize {
                    self.look_at_wallpaper(true);
                }
                if wparam.0 == SPI_SETWORKAREA.0 as usize {
                    self.follow_work_area();
                }
                None
            }
            WM_APP_ANIM_DONE => {
                self.finish_shrink();
                Some(LRESULT(0))
            }
            WM_CLIPBOARDUPDATE => {
                unsafe { SetTimer(Some(self.hwnd()), TIMER_CLIP, CLIP_SETTLE_MS, None); }
                Some(LRESULT(0))
            }
            WM_APP_FRAME => {
                self.glide_frame();
                Some(LRESULT(0))
            }
            WM_APP_PREVIEW => {
                if let (Some(p), Some(s)) = (&mut self.preview, Signal::from_id(wparam.0)) {
                    p.on_signal(s, lparam, &self.dev, self.cfg.current.active_theme());
                }
                Some(LRESULT(0))
            }
            WM_APP_PICKER => {
                if let Some(s) = picker::Signal::from_id(wparam.0) {
                    self.on_picker(s, lparam);
                }
                Some(LRESULT(0))
            }
            WM_CLOSE => {
                self.collapse();
                Some(LRESULT(0))
            }
            WM_HOTKEY => {
                match Job::from_id(wparam.0) {
                    Some(Job::Search) if self.picker.is_none() => self.toggle_search(),
                    Some(Job::Screenshot) => self.take_shot(false),
                    Some(Job::ToggleIsland) if self.picker.is_none() => self.toggle_island(),
                    Some(Job::ToggleSidebar) if self.picker.is_none() => crate::sidebar::toggle(),
                    None if self.picker.is_none() => {
                        if let Some(action) = self.sources.custom_hotkeys.action_for(wparam.0) {
                            self.execute_shortcut(action);
                        }
                    }
                    _ => {}
                }
                Some(LRESULT(0))
            }
            WM_INPUT => {
                if let Some(on) = sources::caps_lock_from_raw_input(lparam) {
                    self.on_event(AppEvent::CapsLock(on));
                }
                None
            }
            WM_POWERBROADCAST => {
                if wparam.0 == 4 {
                    self.suspended = true;
                    self.apply_visibility();
                    self.sync_suite_sources();
                } else if wparam.0 == 10 {
                    self.check_charge_alert();
                } else if matches!(wparam.0, 7 | 18) {
                    if self.suspended {
                        self.suspended = false;
                        self.apply_visibility();
                        self.sync_suite_sources();
                    }
                    if self.sources.daily_from.is_some() {
                        self.tx.send(AppEvent::DailyWallpaper);
                    }
                } else if let Some(b) = sources::brightness_from_broadcast(wparam, lparam) {
                    if self.sources.brightness_primed {
                        self.on_event(AppEvent::Brightness(b));
                    }
                    self.sources.brightness_primed = true;
                }
                Some(LRESULT(1))
            }
            WM_APP_TRAY => {
                let mouse = (lparam.0 as u32) & 0xFFFF;
                if mouse == WM_RBUTTONUP || mouse == WM_LBUTTONUP {
                    self.show_app_menu();
                }
                Some(LRESULT(0))
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                self.picker = None;
                self.refresh_monitor();
                self.on_foreground();
                taskbar::on_displays_changed();
                Some(LRESULT(0))
            }
            m if m == self.taskbar_created && m != 0 => {
                self.tray.readd();
                popup::osd::watch();
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn colours_changed(lparam: LPARAM) -> bool {
    if lparam.0 == 0 {
        return false;
    }
    unsafe { windows::core::PCWSTR(lparam.0 as *const u16).to_string().is_ok_and(|s| s == "ImmersiveColorSet") }
}
