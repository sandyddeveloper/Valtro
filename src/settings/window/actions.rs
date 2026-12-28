//! Click, slider drag, and config persistence actions in the Settings window.

use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{SetTimer, SetWindowTextW};
use windows::core::HSTRING;

use super::super::apps::{self, AppsHit};
use super::super::calendars::{CalHit, PROVIDERS};
use super::super::edit::{toml_array, toml_string};
use super::super::model::{Control, slider_toml, slider_value, toggle_panel};
use super::super::sounds::{SoundHit, SoundTarget};
use super::super::widgets::Pointer;
use super::{CHECK_MS, Hit, TIMER_APPS, TIMER_CHECK, TIMER_SOUND, Win, shell_open};
use crate::calendar::feeds;
use crate::config;
use crate::i18n::tr;
use crate::log;
use crate::ui::touch;

impl Win {
    /// What is under (`x`, `y`): the topmost hit.
    pub(super) fn hit_at(&self, (x, y): (f32, f32)) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h).map(|(_, h)| h.clone())
    }

    pub(super) fn on_down(&mut self, (x, y): (f32, f32)) {
        let Some(hit) = self.hit_at((x, y)) else {
            return;
        };
        match hit {
            Hit::Nav(i) => {
                self.view.page = i;
                self.view.search.clear();
                self.view.search_focused = false;
                self.view.scroll = 0.0;
                self.view.apps_said = None;
                if self.view.pages[i].rows.iter().any(|r| matches!(r.control, Control::AiAdd)) {
                    // What was installed since is found too.
                    apps::look_again();
                    unsafe {
                        SetTimer(Some(self.hwnd), TIMER_APPS, CHECK_MS, None);
                    }
                }
                if self.view.pages[i].rows.iter().any(|r| matches!(r.control, Control::Updates)) {
                    crate::update::check_now_if_stale();
                }
            }
            Hit::Toggle(t, k, on) => {
                self.start_slide(t, k, on);
                self.write(t, k, &on.to_string());
            }
            Hit::Choice(t, k, v) => self.write(t, k, &toml_string(v)),
            Hit::Panel(name, on) => {
                let list = toggle_panel(&self.view.cfg.panels, name, on);
                if list.is_empty() {
                    self.redraw();
                    return;
                }
                self.start_slide("panels", name, on);
                let arr = toml_array(&list);
                self.write_all("", &[("panels", &arr), ("panels_version", &config::PANELS_VERSION.to_string())]);
            }
            Hit::DockStyle(v) => self.write("taskbar", "style", &toml_string(v)),
            Hit::Theme(name) => self.write("", "theme", &toml_string(&name)),
            Hit::Language(code) => self.write("general", "language", &toml_string(code)),
            Hit::Unmute(app) => {
                let list: Vec<String> = self.view.cfg.notifications.muted_apps.iter().filter(|a| **a != app).cloned().collect();
                self.write("notifications", "muted_apps", &toml_array(&list));
            }
            Hit::Unskip(app) => {
                let list: Vec<String> = self.view.cfg.clipboard.skip_apps.iter().filter(|a| **a != app).cloned().collect();
                self.write("clipboard", "skip_apps", &toml_array(&list));
            }
            Hit::OpenData => shell_open(&config::data_dir().to_string_lossy()),
            Hit::OpenConfig => shell_open(&config::config_path().to_string_lossy()),
            Hit::BluetoothAudio => crate::phone::bt_bridge::open_bluetooth_settings(),
            Hit::WheelToggle(name) => {
                use crate::config::WidgetPlace;
                let next = match self.view.cfg.sidebar.place_of(&name) {
                    WidgetPlace::Sidebar => "off",
                    WidgetPlace::Both => "top",
                    WidgetPlace::Top => "both",
                    WidgetPlace::Off => "sidebar",
                };
                self.write("sidebar", &name, &toml_string(next));
            }
            Hit::WheelMove(name, delta) => {
                let order = self.view.cfg.sidebar.moved_order(&name, delta);
                self.write("sidebar", "order", &toml_array(&order));
            }
            h @ (Hit::ShortcutDraftStep(_)
            | Hit::ShortcutAdd
            | Hit::ShortcutRecord(_)
            | Hit::ShortcutCycle(_)
            | Hit::ShortcutToggle(_)
            | Hit::ShortcutDelete(_)
            | Hit::ShortcutSearchFocus
            | Hit::ShortcutSearchClear) => {
                self.handle_shortcut_hit(h);
            }
            Hit::OpenSetupGuide => crate::setup::first_run::open(),
            Hit::FocusSearch => { self.view.search_focused = true; self.view.shortcut_search_focused = false; }
            Hit::ClearSearch => { self.view.search.clear(); self.view.scroll = 0.0; }
            Hit::OpenPhoneDownloads => {
                let dir = crate::phone::transfer::downloads_dir(&self.view.cfg.phone.download_dir);
                shell_open(&dir.to_string_lossy());
            }
            Hit::Project => shell_open(crate::update::PAGE),
            Hit::Support => shell_open(crate::update::SPONSOR),
            Hit::WhatsNew => crate::update::open_whats_new(),
            Hit::CheckUpdate => crate::update::check_now(),
            Hit::InstallUpdate => crate::update::ask_install(),
            Hit::Slider(i, track) => {
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.view.drag = Some((i, track, 0.0));
                self.on_drag(x);
                return;
            }
            Hit::Cal(h) => self.on_calendar(h),
            Hit::Apps(h) => self.on_apps(h),
            Hit::Sound(h) => self.on_sound(h),
        }
        self.redraw();
    }

    fn on_apps(&mut self, h: AppsHit) {
        let cfg = &self.view.cfg;
        let add = |w: &mut Self, new: config::AiApp| match apps::apps_after_adding(&w.view.cfg, new) {
            Some(list) => {
                w.write("ai", "apps", &crate::ai::apps_toml(&list));
                w.view.apps_said = None;
            }
            None => w.view.apps_said = Some(k!("It is in the AI tab already.")),
        };
        match h {
            AppsHit::Show(id, show) => {
                if let Some(list) = apps::hidden_after(cfg, id, show) {
                    self.write("ai", "hidden", &toml_array(&list));
                }
            }
            AppsHit::Remove(i) => {
                let list: Vec<config::AiApp> = cfg.ai.apps.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| a.clone()).collect();
                self.write("ai", "apps", &crate::ai::apps_toml(&list));
            }
            AppsHit::Add(new) => add(self, new),
            AppsHit::Paste => {
                // Only on a press: the clipboard is read once and not kept.
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                match crate::ai::from_paste(&text) {
                    Some(new) => add(self, new),
                    None => self.view.apps_said = Some(k!("The clipboard has no link or program path.")),
                }
            }
            AppsHit::Player(id) => self.write("music", "player", &toml_string(&id)),
        }
    }

    fn on_sound(&mut self, h: SoundHit) {
        let vol = self.view.cfg.sounds.volume;
        match h {
            SoundHit::Tone(target, key) => {
                let (tone_key, _) = target.table_keys();
                self.write("sounds", tone_key, &toml_string(key));
                let custom = target.current(&self.view.cfg).1.to_string();
                crate::sound::preview(key, &custom, vol);
                unsafe { SetTimer(Some(self.hwnd), TIMER_SOUND, CHECK_MS, None); }
            }
            SoundHit::Test(target) => {
                if crate::sound::is_previewing() {
                    crate::sound::stop_preview();
                } else {
                    let (tone, custom) = target.current(&self.view.cfg);
                    crate::sound::preview(tone, custom, vol);
                    unsafe { SetTimer(Some(self.hwnd), TIMER_SOUND, CHECK_MS, None); }
                }
            }
            SoundHit::Clear(target) => {
                let (tone_key, custom_key) = target.table_keys();
                let fallback = if target == SoundTarget::Timer { "radar" } else { "chime" };
                let fallback_toml = toml_string(fallback);
                let keys: Vec<(&str, &str)> = if crate::sound::tones::Tone::parse(target.current(&self.view.cfg).0) == crate::sound::tones::Tone::Custom {
                    vec![(tone_key, &fallback_toml), (custom_key, "\"\"")]
                } else {
                    vec![(custom_key, "\"\"")]
                };
                self.write_all("sounds", &keys);
            }
            SoundHit::Browse(target) => self.browse_custom_sound(target, vol),
        }
    }

    fn browse_custom_sound(&self, target: SoundTarget, volume: u8) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static OPEN: AtomicBool = AtomicBool::new(false);
        if OPEN.swap(true, Ordering::SeqCst) {
            return;
        }
        let raw_hwnd = self.hwnd.0 as isize;
        let _ = std::thread::Builder::new().name("pick-sound".into()).spawn(move || {
            let owner = windows::Win32::Foundation::HWND(raw_hwnd as *mut _);
            if let Some(path) = crate::sound::pick_audio_file(owner, tr("Choose alert sound"), tr("Audio files")) {
                let (tone_key, custom_key) = target.table_keys();
                let _ = super::super::edit::save_keys("sounds", &[(tone_key, "\"custom\""), (custom_key, &toml_string(&path))]);
                crate::sound::preview("custom", &path, volume);
                unsafe {
                    SetTimer(Some(owner), TIMER_SOUND, CHECK_MS, None);
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        Some(owner),
                        windows::Win32::UI::WindowsAndMessaging::WM_ACTIVATE,
                        windows::Win32::Foundation::WPARAM(1),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
            }
            OPEN.store(false, Ordering::SeqCst);
        });
    }

    fn on_calendar(&mut self, h: CalHit) {
        match h {
            CalHit::Provider(i) => self.view.provider = i,
            CalHit::Open(i) => shell_open(PROVIDERS[i.min(PROVIDERS.len() - 1)].page),
            CalHit::Paste => {
                // Only on a press: the clipboard is read once and not kept.
                let text = crate::clipboard::watch::read_text(self.hwnd).unwrap_or_default();
                feeds::add(&text);
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_CHECK, CHECK_MS, None);
                }
            }
            CalHit::Remove(i) => feeds::remove(i),
        }
    }

    pub(super) fn on_drag(&mut self, x: f32) {
        let Some((i, track, _)) = self.view.drag else { return };
        let Some((_, _, min, max, step)) = self.view.slider_of(i) else { return };
        let v = slider_value((x - track.x) / track.w, min, max, step);
        self.view.drag = Some((i, track, v));
        self.redraw();
    }

    pub(super) fn on_drag_end(&mut self) {
        // Taken before letting go, which runs WM_CAPTURECHANGED at once.
        let drag = self.view.drag.take();
        unsafe {
            let _ = ReleaseCapture();
        }
        // A finger leaves nothing under it to light up.
        self.view.ptr = if touch::from_finger() { Pointer::default() } else { Pointer { down: false, ..self.view.ptr } };
        let Some((i, _, v)) = drag else { return };
        if let Some((t, k, _, _, step)) = self.view.slider_of(i) {
            self.write(t, k, &slider_toml(v, step));
        }
        self.redraw();
    }

    /// Sets one key in config.toml (the island reloads it by itself).
    pub(super) fn write(&mut self, table: &str, key: &str, value: &str) {
        self.write_all(table, &[(key, value)]);
    }

    /// The title bar, in the current language.
    pub(super) fn retitle(&self) {
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(tr("Valtro Settings")));
        }
    }

    pub(super) fn write_all(&mut self, table: &str, keys: &[(&str, &str)]) {
        match super::super::edit::save_keys(table, keys) {
            Ok(c) => {
                // The words change at once; the island follows when it reads the file.
                if crate::i18n::apply(&c.general.language) {
                    self.retitle();
                }
                self.view.cfg = c;
            }
            Err(e) => log::debug(&format!("settings: {e}")),
        }
    }
}
