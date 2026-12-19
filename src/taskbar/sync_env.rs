//! Foreground tracking, monitor changes, Windows pin synchronization, and
//! moving Search clear of the dock.

use super::bar::Bar;
use super::{Host, Mode, SEARCH_GAP_DIP, explorer, geometry, pins, winwatch};
use crate::log;
use crate::monitors;
use crate::settings::edit::{save_key, toml_array};

impl Host {
    pub(super) fn on_foreground(&mut self) {
        if self.mode == Mode::Real {
            explorer::rehide();
        }
        if let Some(t) = &self.tray {
            t.ensure_first();
        }
        self.check_explorer();
        self.refresh_hiding();
        self.keep_search_clear();
        let front = winwatch::foreground();
        if front != self.front {
            self.front = front;
            self.bars.iter().for_each(Bar::raise_strip);
            self.recheck_tray_settings();
            self.refresh_lang();
        }
    }

    /// Windows' Search, placed for Windows' hidden taskbar, would cover the
    /// dock on its screen: it goes just clear of it.
    fn keep_search_clear(&self) {
        winwatch::move_search(|panel| {
            let bar = self.bars.iter().find(|b| {
                let m = b.monitor.rect;
                panel.left < m.right && m.left < panel.right && panel.top < m.bottom && m.top < panel.bottom
            })?;
            let gap = (SEARCH_GAP_DIP * bar.monitor.scale).round() as i32;
            geometry::clear_of(panel, bar.area, bar.side, gap)
        });
    }

    pub(super) fn on_displays_changed(&mut self) {
        self.close_apps_modal();
        let all = monitors::enumerate();
        let wanted = geometry::wanted_monitors(&all, self.cfg.monitors);
        let ids: Vec<String> = self.bars.iter().map(|b| b.monitor.id.clone()).collect();
        let (create, remove) = geometry::reconcile(&ids, &wanted);
        self.bars.retain(|b| !remove.contains(&b.monitor.id));
        for b in &mut self.bars {
            if let Some(m) = wanted.iter().find(|m| m.id == b.monitor.id) {
                b.monitor = m.clone();
            }
            if let Err(e) = b.place(&self.dev) {
                log::debug(&format!("taskbar place failed: {e}"));
            }
        }
        self.add_bars(create);
        self.keep_space();
        self.hover = None;
        self.icons.clear();
        self.flyout = None;
        self.peek = None;
        self.fading.clear();
        self.redraw_all();
        self.refresh_hiding();
        self.arm_clock();
        self.arm_live_speed();
        self.watch_power();
        self.watch_tasks();
        self.place_tray();
    }

    /// Windows' own pins changed: picks up new ones, drops unpinned ones.
    pub(super) fn on_windows_pins(&mut self) {
        log::debug("taskbar: Windows' pins changed");
        self.load_pins();
        self.redraw_all();
    }

    /// Feeds the pins to the task list and keeps them synchronized with config.
    pub(super) fn load_pins(&mut self) {
        let windows = pins::import_windows_pins();
        let entries = match &self.cfg.pinned {
            None => windows.clone(),
            Some(list) => {
                let seen = self.cfg.windows_pins.as_deref().unwrap_or(list);
                let kept = match &self.cfg.windows_pins {
                    Some(before) if !windows.is_empty() => pins::drop_unpinned(list, &windows, before, pins::same_app),
                    _ => list.clone(),
                };
                pins::merge_new_pins(&kept, &windows, seen, pins::same_app)
            }
        };
        log::debug(&format!(
            "taskbar: pins {} -> {}, Windows has {}, seen {}",
            self.cfg.pinned.as_ref().map_or(0, Vec::len),
            entries.len(),
            windows.len(),
            self.cfg.windows_pins.as_ref().map_or(0, Vec::len)
        ));
        if self.cfg.pinned.as_ref() != Some(&entries) {
            if let Err(e) = save_key("taskbar", "pinned", &toml_array(&entries)) {
                log::debug(&format!("taskbar: {e}"));
            }
            self.cfg.pinned = Some(entries.clone());
        }
        if !windows.is_empty() && self.cfg.windows_pins.as_ref() != Some(&windows) {
            if let Err(e) = save_key("taskbar", "windows_pins", &toml_array(&windows)) {
                log::debug(&format!("taskbar: {e}"));
            }
            self.cfg.windows_pins = Some(windows);
        }
        self.tasks.set_pins(entries.iter().map(|e| pins::keys_for(e)).collect());
    }
}
