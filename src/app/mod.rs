//! App: owns config, devices, the island visual, panels and the tray; reacts
//! to window messages and `AppEvent`s on the UI thread.
//!
//! By default the closed island lets clicks through and opens on hover.
//! In click mode only the visible island takes clicks. The cursor poll
//! still follows the pointer between monitors.

mod alarms;
mod config_sync;
mod constants;
mod events;
mod glide_input;
mod keyboard;
mod live_draw;
mod meeting_loop;
mod pill_fit;
mod pill_live;
mod pill_suite;
mod pill_vitals;
mod pointer;
mod popups_flow;
mod presence_loop;
mod render_sync;
mod shortcut_exec;
mod state;
mod suite_loop;
mod tabs_flow;
#[cfg(test)]
mod tests;
mod timer_msgs;
mod window_pos;

use std::sync::mpsc::Receiver;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{RegisterWindowMessageW, WM_TIMER};
use windows::core::{Result, w};

use crate::config::{self, Config, ConfigHolder};
use crate::events::{AppEvent, EventSender, WM_APP_EVENT, WM_APP_FOREGROUND, WM_APP_SHOW};
use crate::layout::{RectI, SizeClass};
use crate::log;
use crate::monitors::{self, MonitorInfo};
use crate::panels::Panel;
use crate::popups::{self as popup, PopupKind, PopupQueue};
use crate::presence::{HoverDwell, Presence};
use crate::preview::Preview;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::taskbar;
use crate::tools::{self, picker::Picker};
use crate::ui::hit::HitRegion;
use crate::ui::painter::TextCache;
use crate::update::{self, Finished};
use crate::window::{foreground, tray::Tray};

use constants::GLYPH_UPDATE;
use state::{PointerController, ScrollController, SourceWatchers};
use suite_loop::SuiteController;

pub struct App {
    pub cfg: ConfigHolder,
    config_text: String,
    tx: EventSender,
    rx: Receiver<AppEvent>,
    dev: RenderDevice,
    visual: IslandVisual,
    /// The music's colour the island is tinted with, while it plays.
    tinted: Option<crate::config::Rgba>,
    /// Whether the island is solid now (see `solid_closed`).
    solid_now: bool,
    text: TextCache,
    monitor: MonitorInfo,
    monitor_count: usize,
    size: SizeClass,
    presence: Presence,
    dwell: HoverDwell,
    /// Where the window currently is (physical px).
    window_rect: RectI,
    /// Where the island is heading (physical px).
    target_rect: RectI,
    /// An interrupted spring also posts a completion. Only the last one can restore the clip.
    shape_animations: usize,
    shrinking: bool,
    /// Where the island may sit: the screen less any bar along its top.
    area: RectI,
    /// The strip Windows keeps free for the island, when it does (#28).
    reserved: Option<RectI>,
    paused: bool,
    suspended: bool,
    dirty_redraw: bool,
    polling: bool,
    snow_timer_on: bool,
    snow_acc: f32,
    hover_x: Option<f32>,
    collapse_pending: bool,
    panels: Vec<Box<dyn Panel>>,
    active: usize,
    hits: Vec<HitRegion>,
    scroll_ctl: ScrollController,
    ptr: PointerController,
    /// Looks left before the re-check timer stops.
    recheck_looks: u32,
    popups: PopupQueue,
    /// Popups that wait until the island can show them.
    waiting: Vec<PopupKind>,
    alarm_timer: Option<u32>,
    alarm_reminders: Vec<(String, String)>,
    sources: SourceWatchers,
    privacy: crate::controls::privacy::PrivacySnapshot,
    meeting: meeting_loop::MeetingController,
    /// Opened from elsewhere: give the pointer until this tick (ms) to arrive.
    held_until: Option<u64>,
    preview: Option<Preview>,
    picker: Option<Picker>,
    /// The screenshot waiting for the island to close is of the whole screen.
    shot_whole: bool,
    /// The calendar was opened for want of music, not picked.
    stood_in: bool,
    tray: Tray,
    taskbar_created: u32,
    suite: SuiteController,
    /// Single-instance mutex; released early on Restart.
    mutex: HANDLE,
}

impl App {
    pub fn new(cfg: Config, tx: EventSender, rx: Receiver<AppEvent>, mutex: HANDLE) -> Result<Self> {
        let hwnd = tx.hwnd();
        let dev = RenderDevice::new()?;
        let mut visual = IslandVisual::new(&dev, hwnd)?;
        visual.content_from_island();
        visual.set_theme(cfg.active_theme())?;
        let monitor = window_pos::choose_monitor(&cfg).unwrap_or(MonitorInfo {
            id: String::new(),
            rect: RectI { left: 0, top: 0, right: 1920, bottom: 1080 },
            scale: 1.0,
            primary: true,
        });
        let tray = Tray::add(hwnd, config_sync::tray_visible(&cfg));
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        crate::calendar::feeds::set_notes(cfg.calendar.notes);
        crate::music::session::set_player(&cfg.music.player);
        let panels = config_sync::arrange_panels(&config_sync::panel_ids(&cfg), Vec::new(), &tx);
        config::watch::spawn(config::data_dir(), tx.clone());
        let mut app = App {
            cfg: ConfigHolder { current: cfg },
            config_text: read_config_text(),
            tx,
            rx,
            dev,
            visual,
            tinted: None,
            solid_now: false,
            text: TextCache::default(),
            monitor,
            monitor_count: monitors::enumerate().len(),
            size: SizeClass::Collapsed,
            presence: Presence::Normal,
            dwell: HoverDwell::default(),
            window_rect: RectI::default(),
            target_rect: RectI::default(),
            shape_animations: 0,
            shrinking: false,
            area: RectI::default(),
            reserved: None,
            paused: false,
            suspended: false,
            dirty_redraw: false,
            polling: false,
            snow_timer_on: false,
            snow_acc: 0.65,
            hover_x: None,
            collapse_pending: false,
            panels,
            active: 0,
            hits: Vec::new(),
            scroll_ctl: ScrollController::default(),
            ptr: PointerController::default(),
            recheck_looks: 0,
            popups: PopupQueue::default(),
            waiting: Vec::new(),
            alarm_timer: None,
            alarm_reminders: Vec::new(),
            sources: SourceWatchers::default(),
            privacy: crate::controls::privacy::PrivacySnapshot::default(),
            meeting: meeting_loop::MeetingController::default(),
            held_until: None,
            preview: None,
            picker: None,
            shot_whole: false,
            stood_in: false,
            tray,
            taskbar_created,
            suite: SuiteController::default(),
            mutex,
        };
        crate::taskbar::clock::set_time_format(app.cfg.current.general.time_format);
        crate::ui::painter::text::set_text_scale(app.cfg.current.general.text_scale);
        let brand_new = !app.cfg.current.general.first_run_done && !config::config_path().exists();
        if brand_new {
            config::stamp_new_install_version();
        }
        crate::setup::first_run::sync_env(&app.cfg.current, &app.dev, &app.tx, &app.monitor);
        app.resize_content()?;
        taskbar::sync(&app.cfg.current, &app.dev, &app.tx);
        crate::phone::sync(&app.cfg.current, &app.tx);
        app.update_foreground_watch();
        app.presence = app.compute_presence();
        app.place(app.rest_size(), false)?;
        app.redraw();
        app.apply_visibility();
        app.update_sources();
        app.route_to_panels(&AppEvent::ConfigChanged);
        popup::osd::watch();
        app.tell_tabs();
        crate::shelf::drop::accept(hwnd, app.tx.clone());
        if let Err(e) = crate::clipboard::watch::listen(hwnd) { log::debug(&format!("clipboard listener failed: {e}")); }
        app.apply_autostart(); app.look_at_wallpaper(false); app.sync_ambient_weather();
        crate::todo::remind::start(app.tx.clone());
        let update_from = match update::finish() {
            Some(Finished::New { from }) => {
                app.note(GLYPH_UPDATE, crate::i18n::tr("Updated"), &crate::i18n::trf("This is Valtro {}", &[&env!("CARGO_PKG_VERSION")]));
                Some(from)
            }
            Some(Finished::Not(reason)) => {
                app.push_popup(PopupKind::UpdateError(reason.unwrap_or_else(|| crate::i18n::tr("The update couldn't be put in place. Nothing has changed.").into())));
                None
            }
            None => None,
        };
        if brand_new { crate::setup::first_run::open(); }
        if let Some(from) = update::changelog::check_startup_upgrade(&config::data_dir().join("update"), env!("CARGO_PKG_VERSION"), update_from.as_deref(), app.cfg.current.general.show_whats_new) {
            update::whats_new::open(Some(from));
            update::fetch_notes_if_missing(env!("CARGO_PKG_VERSION"), &app.tx);
        }
        Ok(app)
    }

    pub(super) fn hwnd(&self) -> HWND { self.tx.hwnd() }
    pub(super) fn now_ms() -> u64 { unsafe { GetTickCount64() } }

    pub fn handle_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_APP_EVENT => {
                while let Ok(e) = self.rx.try_recv() {
                    self.on_event(e);
                }
                Some(LRESULT(0))
            }
            WM_APP_SHOW => {
                self.set_paused(false);
                // Only an explicit Settings request or a manual relaunch sends this.
                self.open_settings();
                Some(LRESULT(0))
            }
            WM_APP_FOREGROUND => self.on_foreground_message(),
            WM_TIMER => self.handle_timer_message(wparam),
            _ => self
                .handle_pointer_message(msg, wparam, lparam)
                .or_else(|| self.handle_key_ime_message(msg, wparam, lparam))
                .or_else(|| self.handle_system_message(msg, wparam, lparam)),
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        crate::sound::stop_all();
        crate::phone::shutdown();
        crate::sidebar::shutdown();
        crate::todo::sticky::shutdown();
        crate::notes::desktop_modal::shutdown();
        crate::update::whats_new::shutdown(); crate::setup::first_run::shutdown();
        crate::notifications::toast_host::shutdown();
        taskbar::shutdown();
        tools::convert::end();
        foreground::stop();
        popup::osd::stop();
        self.sources.unregister_brightness_on_drop();
        if !self.mutex.is_invalid() { unsafe { let _ = CloseHandle(self.mutex); } }
    }
}

pub(super) fn read_config_text() -> String {
    std::fs::read_to_string(config::config_path()).unwrap_or_default()
}

/// Loads config at startup; on error returns defaults plus the error.
pub fn load_startup_config() -> (Config, Option<config::ConfigError>) {
    config::migrate_existing_snow_defaults();
    match config::parse(&read_config_text()) {
        Ok(c) => (c, None),
        Err(e) => (Config::default(), Some(e)),
    }
}
