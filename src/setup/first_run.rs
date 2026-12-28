//! Lazy centered First-Run guided setup window (`ValtroFirstRun`, `0` HWNDs when closed).
//! Lets new users pick **Everyday**, **Developer**, or **Gamer** and writes the matching
//! layout into `data/config.toml`.

use std::cell::RefCell;
use std::sync::Once;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    RegisterClassExW, SW_SHOW, SWP_NOACTIVATE, SetForegroundWindow, SetWindowPos, ShowWindow,
    WM_KEYDOWN, WM_LBUTTONDOWN, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::first_run_draw::{MODAL_H, MODAL_W, TourBtn, UserProfile, draw_first_run};
use crate::config::Config;
use crate::events::{AppEvent, EventSender};
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::settings::edit::{save_keys, toml_array};
use crate::ui::painter::{TextCache, draw_on};

const CLASS: PCWSTR = w!("ValtroFirstRun");

struct TourHost {
    hwnd: HWND,
    visual: IslandVisual,
    dev: RenderDevice,
    text: TextCache,
    tx: EventSender,
    cfg: Config,
    monitor: MonitorInfo,
    selected: UserProfile,
    tabs: Vec<String>,
    hits: Vec<(RectF, TourBtn)>,
}

type Env = (Config, RenderDevice, EventSender, MonitorInfo);

thread_local! {
    static ENV: RefCell<Option<Env>> = const { RefCell::new(None) };
    static HOST: RefCell<Option<TourHost>> = const { RefCell::new(None) };
}

/// Applies the chosen starter profile into `config.toml` and marks `first_run_done = true`.
pub fn apply_profile(profile: Option<UserProfile>, tabs: &[String]) {
    let ver = crate::config::PANELS_VERSION.to_string();
    let cfg_ver = crate::config::CONFIG_VERSION.to_string();
    let _ = save_keys("general", &[("first_run_done", "true")]);
    let _ = save_keys("", &[("config_version", &cfg_ver), ("panels_version", &ver)]);
    let Some(p) = profile else {
        let existing = std::fs::read_to_string(crate::config::config_path()).unwrap_or_default();
        if !existing.contains("panels =") {
            let def: Vec<String> = UserProfile::Everyday.default_tabs().iter().map(|s| (*s).into()).collect();
            let _ = save_keys("", &[("panels", &toml_array(&def))]);
        }
        return;
    };
    let chosen: Vec<String> = if tabs.is_empty() {
        p.default_tabs().iter().map(|s| (*s).into()).collect()
    } else {
        crate::config::PANELS.iter().filter(|n| tabs.iter().any(|t| t == *n)).map(|s| (*s).into()).collect()
    };
    let _ = save_keys("", &[("panels", &toml_array(&chosen))]);
    match p {
        UserProfile::Everyday => {
            let _ = save_keys("eyecare", &[("enabled", "true")]);
            let _ = save_keys("popups", &[("charge_alert", "\"both\"")]);
            let _ = save_keys("island", &[("hide_in_fullscreen", "true"), ("idle", "\"clock\"")]);
            let _ = save_keys("sidebar", &[("pinned", &toml_array(&["eyecare".into(), "markets".into()]))]);
        }
        UserProfile::Developer => {
            let _ = save_keys("general", &[("time_format", "\"24h\"")]);
            let _ = save_keys("clipboard", &[("enabled", "true")]);
            let _ = save_keys("sidebar", &[
                ("dev", "\"both\""),
                ("vitals", "\"both\""),
                ("pinned", &toml_array(&["dev".into(), "network".into()])),
            ]);
            let _ = save_keys("island", &[("pill_ci", "true"), ("pill_note", "true")]);
        }
        UserProfile::Gamer => {
            let _ = save_keys("vitals", &[("closed_hud", "true"), ("power_cooldown", "true")]);
            let _ = save_keys("island", &[("hide_in_fullscreen", "true"), ("fullscreen_clock", "true")]);
            let _ = save_keys("notifications", &[("pause_in_fullscreen", "true")]);
            let _ = save_keys("sidebar", &[
                ("vitals", "\"both\""),
                ("pinned", &toml_array(&["vitals".into(), "network".into()])),
            ]);
        }
    }
}

impl TourHost {
    fn redraw(&mut self) {
        let theme = crate::a11y::effective_theme(self.cfg.active_theme());
        let s = self.monitor.scale.max(1.0);
        let full = RectF { x: 0.0, y: 0.0, w: MODAL_W, h: MODAL_H };
        let sel = self.selected;
        let tabs = &self.tabs;
        let mut hits = Vec::new();
        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, s, |p| {
            draw_first_run(p, full, &theme, sel, tabs, &mut hits);
        });
        self.hits = hits;
    }

    fn finish(&self, apply: bool) {
        apply_profile(apply.then_some(self.selected), &self.tabs);
        crate::settings::window::reread();
        self.tx.send(AppEvent::ConfigChanged);
    }

    fn pick_profile(&mut self, prof: UserProfile) {
        self.selected = prof;
        self.tabs = prof.default_tabs().iter().map(|s| (*s).into()).collect();
        crate::a11y::announce(self.hwnd, crate::i18n::tr(prof.title()));
        self.redraw();
    }

    fn on_click(&mut self, lp: LPARAM) -> bool {
        let s = self.monitor.scale.max(1.0);
        let (x, y) = (((lp.0 & 0xFFFF) as i16 as f32) / s, (((lp.0 >> 16) as i16 as f32) / s));
        let Some((_, btn)) = self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).copied() else { return false };
        match btn {
            TourBtn::Pick(prof) => { self.pick_profile(prof); false }
            TourBtn::ToggleTab(idx) => {
                if let Some(&name) = crate::config::PANELS.get(idx) {
                    if let Some(pos) = self.tabs.iter().position(|t| t == name) {
                        if self.tabs.len() > 1 { self.tabs.remove(pos); }
                    } else {
                        self.tabs.push(name.to_string());
                    }
                    self.redraw();
                }
                false
            }
            TourBtn::SelectAll => {
                self.tabs = if self.tabs.len() == crate::config::PANELS.len() {
                    self.selected.default_tabs().iter().map(|s| (*s).into()).collect()
                } else {
                    crate::config::PANELS.iter().map(|s| (*s).into()).collect()
                };
                self.redraw();
                false
            }
            TourBtn::Apply => { self.finish(true); true }
            TourBtn::Skip => { self.finish(false); true }
        }
    }

    fn on_key(&mut self, vk: u16) -> bool {
        let idx = UserProfile::ALL.iter().position(|p| *p == self.selected).unwrap_or(0);
        if vk == VK_LEFT.0 {
            self.pick_profile(UserProfile::ALL[(idx + 2) % 3]);
        } else if vk == VK_RIGHT.0 {
            self.pick_profile(UserProfile::ALL[(idx + 1) % 3]);
        } else if (b'1' as u16..=b'3' as u16).contains(&vk) {
            self.pick_profile(UserProfile::ALL[(vk - b'1' as u16) as usize]);
        } else if vk == VK_RETURN.0 {
            self.finish(true);
            return true;
        } else if vk == VK_ESCAPE.0 {
            self.finish(false);
            return true;
        }
        false
    }
}

fn create_hwnd(r: RectI) -> Result<HWND> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(wndproc), hInstance: inst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: CLASS, ..Default::default()
        });
    });
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            CLASS, w!("Valtro Setup Guide"), WS_POPUP, r.left, r.top, r.width(), r.height(),
            None, None, Some(inst.into()), None,
        )?;
        crate::render::enable_host_backdrop(hwnd);
        Ok(hwnd)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let close = HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() && h.hwnd == hwnd {
            match msg {
                WM_LBUTTONDOWN => return h.on_click(lp),
                WM_KEYDOWN => return h.on_key(wp.0 as u16),
                _ => {}
            }
        }
        false
    });
    if close { shutdown(); return LRESULT(0); }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub fn sync_env(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: &MonitorInfo) {
    ENV.with(|e| { *e.borrow_mut() = Some((cfg.clone(), dev.clone(), tx.clone(), monitor.clone())); });
}

/// Opens the guided profile picker (on first run or on demand from Settings).
pub fn open() {
    let Some((cfg, dev, tx, monitor)) = ENV.with(|e| e.borrow().clone()) else { return };
    if HOST.with(|c| c.borrow().is_some()) { return; }
    let (s, m) = (monitor.scale.max(1.0), monitor.rect);
    let (w, h) = ((MODAL_W * s).round() as i32, (MODAL_H * s).round() as i32);
    let r = RectI { left: m.left + (m.width() - w) / 2, top: m.top + (m.height() - h) / 2, right: m.left + (m.width() + w) / 2, bottom: m.top + (m.height() + h) / 2 };
    if let Ok(hwnd) = create_hwnd(r) && let Ok(mut visual) = IslandVisual::new(&dev, hwnd) {
        visual.content_from_island();
        let _ = visual.set_backdrop_visible(true);
        let _ = visual.resize_content(&dev, w as f32, h as f32);
        visual.snap_content_next_shape();
        let _ = visual.set_shape(Vector2 { x: w as f32, y: h as f32 }, Vector2::default(), 22.0 * s, None, 0.0, false);
        HOST.with(|c| {
            let tabs = UserProfile::Everyday.default_tabs().iter().map(|s| (*s).into()).collect();
            *c.borrow_mut() = Some(TourHost { hwnd, visual, dev, text: TextCache::default(), tx, cfg, monitor, selected: UserProfile::Everyday, tabs, hits: Vec::new() });
            if let Some(h) = c.borrow_mut().as_mut() { h.redraw(); }
        });
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), r.left, r.top, w, h, SWP_NOACTIVATE);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        crate::a11y::announce(hwnd, crate::i18n::tr("Welcome to Valtro. Choose Everyday, Developer, or Gamer."));
    }
}

pub fn shutdown() {
    if let Some(hwnd) = HOST.with(|c| c.borrow_mut().take().map(|h| h.hwnd)) {
        unsafe { let _ = DestroyWindow(hwnd); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_defaults_false_and_profile_keys_parse_cleanly() {
        assert!(!Config::default().general.first_run_done);
        let text = " [general]\nfirst_run_done = true\ntime_format = \"24h\"\n[sidebar]\npinned = [\"dev\", \"network\"]\n";
        let c = crate::config::parse(text).unwrap();
        assert!(c.general.first_run_done);
        assert_eq!(c.sidebar.pinned, ["dev", "network"]);
    }
}
