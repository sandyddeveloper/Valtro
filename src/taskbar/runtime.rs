//! Thread-local host ownership, re-entrant message queuing, and public
//! lifecycle entry points.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::ABN_POSCHANGED;
use windows::Win32::UI::WindowsAndMessaging::{PBT_POWERSETTINGCHANGE, RegisterWindowMessageW, SPI_SETWORKAREA, WM_CLOSE, WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_TIMER};
use windows::core::w;

use super::host::Host;
use super::state::shown_lang;
use super::{Deferred, Mode, TIMER_CLOCK, TIMER_SNOW, desktop_hide, flyout, mode_of, same_bars};
use crate::config::Config;
use crate::events::{AppEvent, EventSender, WM_APP_ANIM_DONE, WM_APP_APPBAR, WM_APP_NET, WM_APP_NUMBER, WM_APP_PINS, WM_APP_TASKS};
use crate::notifications::store::NotifItem;
use crate::render::device::RenderDevice;

thread_local! {
    /// How long the dock's animations take next to the usual ones (see
    /// `BarSpeed`), for the popups it opens.
    pub(in crate::taskbar) static PACE: Cell<f32> = const { Cell::new(1.0) };
    pub(in crate::taskbar) static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    /// True while the host runs; see the module notes.
    pub(in crate::taskbar) static BUSY: Cell<bool> = const { Cell::new(false) };
    static QUEUE: RefCell<VecDeque<Deferred>> = const { RefCell::new(VecDeque::new()) };
    /// Whether our bar is replacing Windows' (readable while busy).
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    /// Whether the island is paused, as `App` last said; the dock menu's
    /// "Pause notch" line reads it.
    static PAUSED: Cell<bool> = const { Cell::new(false) };
    /// The shell hook's message id (0 until registered; readable while busy).
    pub(in crate::taskbar) static SHELL_MSG: Cell<u32> = const { Cell::new(0) };
    /// The notifications as last reported, for a dock started later.
    pub(in crate::taskbar) static NOTES: RefCell<Vec<NotifItem>> = const { RefCell::new(Vec::new()) };
    /// What Explorer broadcasts when it has made its taskbar.
    pub(in crate::taskbar) static CREATED_MSG: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
}

/// The dock's animation pace, for a popup's visual.
pub(in crate::taskbar) fn pace() -> f32 {
    PACE.with(Cell::get)
}

/// Explorer's taskbar may have changed: it is new, or the space it holds is.
pub(in crate::taskbar) fn is_explorer_news(msg: u32, wp: WPARAM) -> bool {
    (msg != 0 && msg == CREATED_MSG.with(|m| *m))
        || (msg == WM_SETTINGCHANGE && wp.0 as u32 == SPI_SETWORKAREA.0)
        || (msg == WM_APP_APPBAR && wp.0 as u32 == ABN_POSCHANGED)
}

/// Runs `f` on the host unless it is already running; `None` when busy.
pub(in crate::taskbar) fn enter<R>(f: impl FnOnce(&mut Option<Host>) -> R) -> Option<R> {
    if BUSY.get() {
        return None;
    }
    BUSY.set(true);
    let r = HOST.with_borrow_mut(f);
    ENABLED.set(HOST.with_borrow(|h| h.as_ref().is_some_and(|h| h.mode == Mode::Real)));
    BUSY.set(false);
    while let Some(job) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
        run(job);
    }
    Some(r)
}

pub(in crate::taskbar) fn run(job: Deferred) {
    if BUSY.get() {
        QUEUE.with_borrow_mut(|q| q.push_back(job));
        return;
    }
    enter(|slot| match job {
        Deferred::Sync(cfg, dev, tx) => sync_slot(slot, &cfg, &dev, &tx),
        Deferred::Foreground => slot.iter_mut().for_each(Host::on_foreground),
        Deferred::Displays => slot.iter_mut().for_each(Host::on_displays_changed),
        Deferred::Shutdown => drop(slot.take()),
        Deferred::Clock => slot.iter_mut().for_each(Host::tick),
        Deferred::Snow => slot.iter_mut().for_each(Host::tick_snow),
        Deferred::AnimDone(key) => slot.iter_mut().for_each(|h| h.on_anim_done(key)),
        Deferred::Battery => slot.iter_mut().for_each(Host::refresh_battery),
        Deferred::Mic => slot.iter_mut().for_each(Host::refresh_mic),
        Deferred::Sound(now) => slot.iter_mut().for_each(|h| h.refresh_sound(now)),
        Deferred::Shell(code, lp) => slot.iter_mut().for_each(|h| h.on_shell(code, lp)),
        Deferred::Window(w) => slot.iter_mut().for_each(|h| h.on_window(w)),
        Deferred::PeekClick(w, msg, lp) => {
            if let Some(h) = slot.as_mut()
                && h.peek.as_ref().is_some_and(|p| p.hwnd.0 as isize == w)
            {
                h.on_peek(msg, LPARAM(lp));
            }
        }
        Deferred::Close(w) => slot.iter_mut().for_each(|h| h.on_close(w)),
        Deferred::Tray => slot.iter_mut().for_each(Host::on_tray_changed),
        Deferred::Explorer => slot.iter_mut().for_each(Host::check_explorer),
        Deferred::Notifications(all) => slot.iter_mut().for_each(|h| h.on_notifications(&all)),
        Deferred::Number(n, new) => slot.iter_mut().for_each(|h| h.on_number(n, new)),
        Deferred::Pins => slot.iter_mut().for_each(Host::on_windows_pins),
        Deferred::Net => slot.iter_mut().for_each(Host::on_net_changed),
        Deferred::RefreshTimers => slot.iter_mut().for_each(|h| {
            h.sync_snow_timer();
            h.arm_live_speed();
        }),
    });
}

/// Starts, changes or stops the taskbar to match `cfg.taskbar`.
pub fn sync(cfg: &Config, dev: &RenderDevice, tx: &EventSender) {
    run(Deferred::Sync(Box::new(cfg.clone()), dev.clone(), tx.clone()));
}

fn sync_slot(slot: &mut Option<Host>, cfg: &Config, dev: &RenderDevice, tx: &EventSender) {
    let want = mode_of(&cfg.taskbar);
    if let Some(h) = slot.as_mut()
        && Some(h.mode) == want
        && same_bars(&h.cfg, &cfg.taskbar)
    {
        let pins_changed = h.cfg.pinned != cfg.taskbar.pinned;
        h.cfg = cfg.taskbar.clone();
        PACE.with(|p| p.set(h.cfg.speed.pace()));
        for b in &mut h.bars {
            b.visual.set_pace(h.cfg.speed.pace());
            b.set_status_order(&h.cfg.status_order);
            let snow_pad_changed = b.snow.enabled != h.cfg.snow
                || (b.snow.effect == crate::config::AmbientEffect::Embers) != (h.cfg.effect == crate::config::AmbientEffect::Embers);
            b.snow.sync_cfg(&h.cfg);
            if snow_pad_changed {
                let _ = b.place(&h.dev);
            }
        }
        if pins_changed {
            h.load_pins();
        }
        h.set_theme(cfg.active_theme());
        h.lang = shown_lang(h.cfg.language);
        desktop_hide::sync(h.cfg.clean_desktop);
        if !h.cfg.apps_button {
            h.close_apps_modal();
        } else if let Some(m) = h.apps_modal.as_mut() {
            m.sync_cfg(&h.cfg, dev, &h.text, cfg.active_theme());
        }
        if !h.cfg.workspaces {
            h.close_snap_modal();
        }
        h.refresh_tray();
        if h.flyout.as_ref().is_some_and(|f| f.flyout.kind == flyout::FlyoutKind::TrayOverflow && !h.bar_has_tray(f.bar)) {
            h.close_flyout();
        }
        h.arm_live_speed();
        h.sync_snow_timer();
        h.redraw_all();
        h.keep_space();
        h.refresh_hiding();
        return;
    }
    drop(slot.take());
    *slot = want.and_then(|mode| Host::start(mode, cfg, dev, tx));
}

/// Events the bar reacts to.
pub fn on_event(e: &AppEvent) {
    match e {
        AppEvent::TrayChanged => run(Deferred::Tray),
        AppEvent::MicMuted(_) => run(Deferred::Mic),
        AppEvent::AudioDeviceChanged => {
            run(Deferred::Mic);
            run(Deferred::Sound(None));
        }
        AppEvent::Volume { level, muted, .. } => run(Deferred::Sound(Some((*level, *muted)))),
        AppEvent::Notifications(all) => {
            use crate::notifications::windows_settings::{Allowed, for_app};
            let all: Vec<NotifItem> = all.iter().filter(|i| for_app(&i.aumid) != Allowed::Nothing).cloned().collect();
            NOTES.with_borrow_mut(|n| *n = all.clone());
            run(Deferred::Notifications(all));
        }
        _ => {}
    }
}

/// The foreground window changed.
pub fn on_foreground() {
    run(Deferred::Foreground);
}

/// Monitors were added, removed, moved or rescaled.
pub fn on_displays_changed() {
    run(Deferred::Displays);
}

/// Takes the bars down and gives Windows' taskbar back.
pub fn shutdown() {
    run(Deferred::Shutdown);
}

/// Whether our bar is replacing Windows' right now (not a preview).
pub fn enabled() -> bool {
    ENABLED.get()
}

/// Tells the dock whether the island is paused (App on the UI thread).
pub fn set_paused(paused: bool) {
    let changed = PAUSED.with(|p| p.replace(paused) != paused);
    if changed {
        run(Deferred::RefreshTimers);
    }
}

/// Whether the island is paused, as `App` last said.
pub(in crate::taskbar) fn paused() -> bool {
    PAUSED.with(|p| p.get())
}

/// Window procedure hook for every taskbar window.
pub fn route(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if BUSY.get() {
        let queued = match msg {
            m if m == WM_TIMER && wp.0 == TIMER_CLOCK => Some(Deferred::Clock),
            m if m == WM_TIMER && wp.0 == TIMER_SNOW => Some(Deferred::Snow),
            m if m == WM_APP_ANIM_DONE => Some(Deferred::AnimDone(hwnd.0 as isize)),
            m if m == WM_POWERBROADCAST && wp.0 as u32 == PBT_POWERSETTINGCHANGE => Some(Deferred::Battery),
            m if m != 0 && m == SHELL_MSG.get() => Some(Deferred::Shell(wp.0, lp.0)),
            m if m == WM_APP_TASKS => Some(Deferred::Window(wp.0 as isize)),
            m if m == WM_APP_NET => Some(Deferred::Net),
            m if m == WM_APP_PINS => Some(Deferred::Pins),
            m if m == WM_APP_NUMBER => Some(Deferred::Number(wp.0, lp.0 != 0)),
            _ if is_explorer_news(msg, wp) => Some(Deferred::Explorer),
            m if m == WM_CLOSE => Some(Deferred::Close(hwnd.0 as isize)),
            _ => None,
        };
        if let Some(job) = queued {
            QUEUE.with_borrow_mut(|q| q.push_back(job));
            return Some(LRESULT(0));
        }
        return None;
    }
    enter(|slot| slot.as_mut().and_then(|h| h.on_message(hwnd, msg, wp, lp))).flatten()
}
