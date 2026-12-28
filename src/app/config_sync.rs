//! Panel construction, config reload/apply loops, system theme hooks, and source setup.

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::config::{self, BatteryOpens, Config};
use crate::events::{AppEvent, EventSender};
use crate::layout::SizeClass;
use crate::log;
use crate::music::panel::MusicPanel;
use crate::panels::{Ctx, Panel, PanelId, panel_order};
use crate::popups::PopupKind;
use crate::popups::sources::{self, BluetoothWatch, WifiWatch};
use crate::popups::volume_keys::{self, VolumeKeys};
use crate::preview::Preview;
use crate::taskbar;
use crate::tools::panel::ToolsPanel;
use crate::ui::tabs::TabSlide;
use crate::update;
use crate::window::hotkeys::{JOBS, Job};

use super::constants::{DAILY_MS, TIMER_DAILY, TIMER_KEYS, TIMER_PREVIEW};
use super::presence_loop::allows_island_action;
use super::{App, read_config_text};

impl App {
    /// Starts/stops popup sources to match `popups.*` flags.
    pub(super) fn update_sources(&mut self) {
        let p = self.cfg.current.popups.clone();
        let hwnd = self.hwnd();
        let t = &self.cfg.current.taskbar;
        self.sources.ensure_audio(p.volume || p.mic || (t.enabled && t.mic) || self.cfg.current.island.privacy_bar, &self.tx);
        self.sources.ensure_privacy(self.cfg.current.island.privacy_bar, &self.tx);
        if !self.cfg.current.island.privacy_bar { self.privacy = Default::default(); }
        if p.caps_lock != self.sources.caps_registered {
            self.sources.caps_registered = if p.caps_lock { sources::register_caps_lock(hwnd).is_ok() } else { self.sources.stop_caps_lock(); false };
        }
        if p.brightness && self.sources.brightness.is_none() {
            self.sources.brightness_primed = false;
            self.sources.brightness = sources::register_brightness(hwnd);
        } else if !p.brightness {
            self.sources.unregister_brightness_on_drop();
        }
        if (p.bluetooth || p.bluetooth_gone) && self.sources.bluetooth.is_none() {
            self.sources.bluetooth = BluetoothWatch::new(self.tx.clone()).inspect_err(|e| log::debug(&format!("bluetooth watch failed: {e}"))).ok();
        } else if !(p.bluetooth || p.bluetooth_gone) {
            self.sources.bluetooth = None;
        }
        if p.wifi && self.sources.wifi.is_none() {
            self.sources.wifi = WifiWatch::new(self.tx.clone()).inspect_err(|e| log::debug(&format!("wifi watch failed: {e}"))).ok();
        } else if !p.wifi {
            self.sources.wifi = None;
        }
        if p.volume && self.sources.volume_keys.is_none() {
            self.sources.volume_keys = VolumeKeys::start().inspect_err(|e| log::debug(e)).ok();
        } else if !p.volume {
            self.sources.volume_keys = None;
        }
        self.update_volume_keys();
        self.update_daily();
        self.check_charge_alert();
        self.sync_suite_sources();
        update::sync(self.cfg.current.general.updates, &self.tx);
        self.try_auto_install();
        self.update_hotkeys();
        if !self.cfg.current.preview.enabled {
            self.preview = None;
        } else if self.preview.is_none() {
            self.preview = Some(Preview::start(self.tx.clone(), TIMER_PREVIEW));
        }
    }

    /// Asks Windows for the keys in the settings.
    pub(super) fn update_hotkeys(&mut self) {
        let hwnd = self.hwnd();
        let mut refused = Vec::new();
        for job in JOBS {
            let has = |id| self.panels.iter().any(|p| p.id() == id);
            let key = match job {
                Job::Search if has(PanelId::Search) => self.cfg.current.search.key,
                Job::Screenshot if has(PanelId::Tools) => self.cfg.current.screenshots.key,
                Job::ToggleIsland => self.cfg.current.island.key,
                Job::ToggleSidebar if self.cfg.current.sidebar.enabled => self.cfg.current.sidebar.key,
                _ => Default::default(),
            };
            if !self.sources.hotkeys.set(hwnd, job, key) {
                refused.push(key);
            }
        }
        for key in self.sources.refused.note(&refused) {
            self.push_popup(PopupKind::Error(crate::i18n::trf("{} is taken by another app. Pick other keys in Settings.", &[&key])));
        }
        let custom_items = crate::window::custom_hotkeys::load();
        let _ = self.sources.custom_hotkeys.sync(self.hwnd(), &custom_items);
        unsafe {
            match self.sources.refused.wait() {
                Some(ms) => {
                    SetTimer(Some(hwnd), TIMER_KEYS, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(hwnd), TIMER_KEYS);
                }
            }
        }
    }

    /// Looks for the picture of the day now and then while that is on.
    fn update_daily(&mut self) {
        let wp = &self.cfg.current.wallpapers;
        let from = wp.section().map(|s| (s, crate::wallpaper::keyword::clean_keyword(&wp.keyword), wp.quality));
        if from == self.sources.daily_from { return; }
        self.sources.daily_from = from;
        let custom_items = crate::window::custom_hotkeys::load();
        let _ = self.sources.custom_hotkeys.sync(self.hwnd(), &custom_items);
        unsafe {
            if self.sources.daily_from.is_some() {
                SetTimer(Some(self.hwnd()), TIMER_DAILY, DAILY_MS, None);
                self.tx.send(AppEvent::DailyWallpaper);
            } else { let _ = KillTimer(Some(self.hwnd()), TIMER_DAILY); }
        }
    }

    /// The volume keys are ours exactly while the notch would show their popup.
    pub(super) fn update_volume_keys(&self) {
        let shows = self.cfg.current.popups.volume
            && allows_island_action(self.paused, self.presence)
            && self.size != SizeClass::Expanded;
        volume_keys::set_taking(shows && self.sources.volume_keys.is_some());
    }

    /// Re-reads config.toml; on a parse error the last good config stays.
    pub(super) fn reload_config(&mut self) {
        let custom_items = crate::window::custom_hotkeys::load();
        let _ = self.sources.custom_hotkeys.sync(self.hwnd(), &custom_items);
        let text = read_config_text();
        if text == self.config_text {
            return;
        }
        self.config_text = text;
        if let Err(e) = self.cfg.reload(&self.config_text) {
            self.on_event(AppEvent::ConfigError(e));
            return;
        }
        self.apply_config();
        self.apply_autostart();
        self.look_at_wallpaper(false);
    }

    pub(super) fn on_wallpaper_colours(&mut self) {
        if self.cfg.reload(&self.config_text).is_ok()
            && (self.cfg.current.theme == config::WALLPAPER_THEME || self.cfg.current.general.chameleon)
        {
            self.apply_config();
        }
        crate::settings::window::reread();
    }

    pub(super) fn follow_windows_accent(&mut self) {
        if !self.cfg.current.general.windows_accent || !config::accent::set(config::accent::read()) {
            return;
        }
        if self.cfg.reload(&self.config_text).is_ok() {
            self.apply_config();
            self.redraw();
        }
        crate::settings::window::reread();
    }

    pub(super) fn look_at_wallpaper(&self, changed: bool) {
        if self.cfg.current.theme == config::WALLPAPER_THEME || self.cfg.current.general.chameleon {
            crate::wallpaper::colours::look(changed, self.tx.clone());
        }
    }

    pub(super) fn sync_ambient_weather(&self) {
        let auto_fx = self.cfg.current.island.effect == crate::config::AmbientEffect::Auto || self.cfg.current.taskbar.effect == crate::config::AmbientEffect::Auto;
        let want = auto_fx || self.panels.iter().any(|p| p.id() == PanelId::Widgets);
        let place = if self.cfg.current.widgets.auto_location { "" } else { self.cfg.current.widgets.place.trim() };
        if !want || (place.is_empty() && !self.cfg.current.widgets.auto_location) || !crate::render::snow::WinterSnow::weather_needs_refresh() { return; }
        static ASKED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        let mut guard = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60)) {
            return;
        }
        *guard = Some(std::time::Instant::now());
        crate::widgets::weather::fetch(place.to_string(), self.tx.clone());
    }

    pub(super) fn apply_autostart(&self) {
        let enabled = self.cfg.current.general.start_with_windows;
        let fast = self.cfg.current.general.fast_startup;
        crate::net::spawn("autostart", move || {
            if let Err(e) = crate::autostart::apply_mode(enabled, fast) {
                log::debug(&format!("start with windows failed: {e}"));
            }
        });
    }

    pub(super) fn apply_config(&mut self) {
        if crate::i18n::apply(&self.cfg.current.general.language) {
            crate::settings::window::reread();
        }
        crate::taskbar::clock::set_time_format(self.cfg.current.general.time_format);
        crate::ui::painter::text::set_text_scale(self.cfg.current.general.text_scale);
        self.set_island_theme();
        crate::calendar::feeds::set_notes(self.cfg.current.calendar.notes);
        crate::music::session::set_player(&self.cfg.current.music.player);
        crate::phone::sync(&self.cfg.current, &self.tx);
        self.tray.set_visible(tray_visible(&self.cfg.current));
        let cfg = &self.cfg.current;
        taskbar::sync(cfg, &self.dev, &self.tx);
        let new_order = panel_ids(cfg);
        let old_order: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
        if new_order != old_order {
            self.ptr.tab_slide = TabSlide::default();
            let active_id = old_order.get(self.active).copied();
            let old = std::mem::take(&mut self.panels);
            self.panels = arrange_panels(&new_order, old, &self.tx);
            self.active = active_id.and_then(|id| self.panels.iter().position(|p| p.id() == id)).unwrap_or(0);
        }
        self.update_foreground_watch();
        self.tell_tabs();
        let hwnd = self.tx.hwnd();
        for p in self.panels.iter_mut() {
            let mut ctx = Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev };
            p.on_event(&AppEvent::ConfigChanged, &mut ctx);
        }
        self.sync_more_config();
        self.presence = self.compute_presence();
        if self.size != SizeClass::Expanded && !self.size.is_popup() {
            self.size = self.rest_size();
        }
        self.refresh_monitor();
        self.apply_visibility();
        self.update_sources();
        self.look_at_wallpaper(false);
        self.sync_ambient_weather();
        self.redraw();
    }

    /// Dragged files go to the tabs there are.
    pub(super) fn tell_tabs(&self) {
        let has = |id| self.panels.iter().any(|p| p.id() == id);
        crate::shelf::drop::set_tabs(has(PanelId::Shelf), has(PanelId::Tools));
    }
}

pub(super) fn panel_ids(cfg: &Config) -> Vec<PanelId> {
    let windows_quick = cfg.taskbar.enabled && cfg.taskbar.battery == BatteryOpens::Windows;
    let s = &cfg.sidebar;
    let mut order: Vec<PanelId> = panel_order(&cfg.panels).into_iter().filter(|id| !((windows_quick && *id == PanelId::Controls) || (*id == PanelId::Vitals && !s.vitals.shows_top()))).collect();
    for (show, id) in [(s.network.shows_top(), PanelId::Network), (s.markets.shows_top(), PanelId::Markets), (s.dev.shows_top(), PanelId::Dev), (s.bluetooth.shows_top(), PanelId::BtGrid), (s.eyecare.shows_top(), PanelId::EyeCare)] {
        if show && !order.contains(&id) { order.push(id); }
    }
    if order.is_empty() { vec![PanelId::Music] } else { order }
}

pub(super) fn tray_visible(cfg: &Config) -> bool { cfg.general.show_tray_icon }

pub(super) fn arrange_panels(ids: &[PanelId], mut old: Vec<Box<dyn Panel>>, tx: &EventSender) -> Vec<Box<dyn Panel>> {
    ids.iter().map(|id| old.iter().position(|p| p.id() == *id).map_or_else(|| make_panel(*id, tx), |i| old.swap_remove(i))).collect()
}

pub(super) fn make_panel(id: PanelId, tx: &EventSender) -> Box<dyn Panel> {
    match id {
        PanelId::Music => Box::new(MusicPanel::new(tx.clone())),
        PanelId::Ai => Box::new(crate::ai::panel::AiPanel::default()),
        PanelId::Phone => Box::new(crate::phone::panel::PhonePanel::new()),
        PanelId::Calendar => Box::new(crate::calendar::panel::CalendarPanel::new(tx)),
        PanelId::Todo => Box::new(crate::todo::panel::TodoPanel::new()),
        PanelId::Notes => Box::new(crate::notes::panel::NotesPanel::new()),
        PanelId::Shelf => Box::new(crate::shelf::panel::ShelfPanel::new()),
        PanelId::ScreenTime => Box::new(crate::screentime::panel::TimePanel::new()),
        PanelId::Widgets => Box::new(crate::widgets::panel::WidgetsPanel::new()),
        PanelId::Vitals => Box::new(crate::vitals::panel::VitalsPanel::new()),
        PanelId::Network => Box::new(crate::network::panel::NetworkPanel::new()),
        PanelId::Markets => Box::new(crate::network::markets_panel::MarketsPanel::new()),
        PanelId::Dev => Box::new(crate::dev::panel::DevPanel::new()),
        PanelId::BtGrid => Box::new(crate::controls::bt_panel::BtGridPanel::new()),
        PanelId::EyeCare => Box::new(crate::widgets::eyecare_panel::EyeCarePanel::new()),
        PanelId::Wallpapers => Box::new(crate::wallpaper::panel::WallPanel::new()),
        PanelId::Search => Box::new(crate::search::panel::SearchPanel::new()),
        PanelId::Tools => Box::new(ToolsPanel::new()),
        PanelId::TaskMgr => Box::new(crate::task_manager::panel::TaskPanel::new()),
        PanelId::Clipboard => Box::new(crate::clipboard::panel::ClipPanel::new()),
        PanelId::Notifications => Box::new(crate::notifications::panel::NotifPanel::new(tx)),
        PanelId::Controls => Box::new(crate::controls::panel::ControlsPanel::new()),
    }
}
