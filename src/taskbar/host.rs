//! The taskbar `Host` state object, startup (`start`), bar lookup, and cleanup (`Drop`).

use std::collections::HashMap;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Power::HPOWERNOTIFY;

use super::bar::{Bar, BarHit, Net, Sound};
use super::explorer::Marker;
use super::geometry::Side;
use super::runtime::{NOTES, PACE, SHELL_MSG};
use super::state::{mic_muted, shown_lang, speaker};
use super::tasks::TaskList;
use super::watchdog::Watchdog;
use super::{
    Mode, apps_modal, badges, buttons, drag, drop, explorer, flyout, geometry, handle, icons, lang, net, numkeys, peek, snap_flyout, tip, tray, traybar,
    winwatch, workarea,
};
use crate::config::{Config, TaskbarCfg, Theme};
use crate::events::{AppEvent, EventSender};
use crate::layout::RectI;
use crate::log;
use crate::monitors;
use crate::render::device::RenderDevice;
use crate::ui::painter::TextCache;

pub(super) struct Host {
    pub(super) mode: Mode,
    /// Resolved once per start, before Windows' bar is hidden.
    pub(super) side: Side,
    pub(super) cfg: TaskbarCfg,
    pub(super) theme: Theme,
    pub(super) dev: RenderDevice,
    pub(super) tx: EventSender,
    pub(super) text: TextCache,
    pub(super) bars: Vec<Bar>,
    /// Floating right-edge handles when `right_handle` is enabled and an app is open.
    pub(super) handles: Vec<handle::EdgeHandle>,
    /// What to put back in Windows (Real mode, once Windows' bar is hidden).
    pub(super) marker: Option<Marker>,
    /// Keeps Windows' taskbar hidden meanwhile.
    pub(super) keeper: Option<explorer::Keeper>,
    pub(super) watchdog: Option<Watchdog>,
    /// Windows' main taskbar window as last hidden: another one means
    /// Explorer restarted.
    pub(super) explorer: Option<isize>,
    /// Looks left at a restarted Explorer (see `TIMER_EXPLORER`).
    pub(super) explorer_looks: u32,
    /// Looks left for tray icons of an app End task ended.
    pub(super) dead_looks: u32,
    pub(super) work_guard: workarea::Guard,
    /// The strips our docks last kept from maximised windows.
    pub(super) held: Vec<RectI>,
    /// The strips our docks last kept, so the island hears only of changes.
    pub(super) kept: Vec<RectI>,
    /// The bar (raw HWND) and part under the pointer.
    pub(super) hover: Option<(isize, BarHit)>,
    /// Whether the microphone is muted; `None` without one.
    pub(super) mic: Option<bool>,
    /// The speaker as its button last showed it; `None` without one.
    pub(super) sound: Option<Sound>,
    /// The keyboard language as last drawn; `None` with only one.
    pub(super) lang: Option<lang::LangLabel>,
    /// (percent, charging) as last drawn; `None` without a battery.
    pub(super) battery: Option<(u8, bool)>,
    /// Windows' quick settings had focus as the battery was pressed.
    pub(super) quick_was_open: bool,
    /// Whether Windows' Start was open when its button was pressed.
    pub(super) start_was_open: bool,
    /// Whether Windows' Search was open when its button was pressed.
    pub(super) search_was_open: bool,
    /// The network as its button last showed it.
    pub(super) net: Net,
    /// The network's speed, while its popup shows.
    pub(super) speed: Option<net::Speed>,
    /// The speed that always shows, when it is on.
    pub(super) live: Option<net::Live>,
    /// Battery and power source notifications, on the first bar.
    pub(super) power: Vec<HPOWERNOTIFY>,
    /// Running windows and pins, grouped into buttons.
    pub(super) tasks: TaskList,
    /// The window in front when last looked at.
    pub(super) front: Option<isize>,
    /// The app a language picked on the dock goes to.
    pub(super) lang_target: isize,
    /// The bar (raw HWND) the shell hook reports to.
    pub(super) watching: Option<isize>,
    pub(super) icons: icons::IconCache,
    pub(super) flyout: Option<buttons::OpenFlyout>,
    /// The last flyout to close, which bar it was on, and when (ms since boot).
    pub(super) last_close: Option<(flyout::FlyoutKind, usize, u64)>,
    pub(super) apps_modal: Option<apps_modal::AppsModal>,
    pub(super) last_apps_close: Option<(usize, u64)>,
    pub(super) snap_modal: Option<snap_flyout::SnapModal>,
    pub(super) last_snap_close: Option<(usize, u64)>,
    /// When a right click went to an icon in the "^" flyout (ms since boot):
    /// its menu is coming.
    pub(super) tray_menu: Option<u64>,
    /// Closed flyouts still fading out.
    pub(super) fading: Vec<flyout::Flyout>,
    /// Receives apps' tray icons while ours replaces Windows' bar.
    pub(super) tray: Option<tray::host::TrayHost>,
    pub(super) tray_view: traybar::TrayView,
    /// The label naming what the pointer rests on.
    pub(super) tip: tip::Tip,
    /// Previews of an app's windows.
    pub(super) peek: Option<peek::Peek>,
    /// Where the pointer was as it came onto the button it is on (screen px).
    pub(super) aim: Option<(i32, i32)>,
    /// A button crossed on the way to the previews (bar, group): it shows
    /// its own only if the pointer stays on it.
    pub(super) aim_wait: Option<(usize, usize)>,
    pub(super) badges: badges::Badges,
    /// The screen (monitor id) each window is on.
    pub(super) screens: HashMap<isize, String>,
    /// A button held down, or dragged.
    pub(super) press: Option<drag::Press>,
    /// A press on an icon in the "^" flyout.
    pub(super) flyout_press: Option<drag::FlyoutPress>,
    /// Something dragged over the dock from elsewhere.
    pub(super) over: drop::DragOver,
    /// Win+1 to 9, while ours replaces Windows' taskbar.
    pub(super) number_keys: Option<numkeys::NumberKeys>,
    /// Whether the 30fps dock snowfall timer is currently armed.
    pub(super) snow_timer_on: bool,
    /// Bar HWND currently arming `TIMER_TOPMOST` while an external topmost app is focused.
    pub(super) topmost_watch: Option<isize>,
}

impl Host {
    /// Builds the bars; in Real mode hides Windows' bar first. `None` (with
    /// Windows' bar given back) when no bar could be made.
    pub(super) fn start(mode: Mode, cfg: &Config, dev: &RenderDevice, tx: &EventSender) -> Option<Host> {
        PACE.with(|p| p.set(cfg.taskbar.speed.pace()));
        let mut h = Host {
            mode,
            side: geometry::resolve_side(cfg.taskbar.edge, explorer::windows_side()),
            cfg: cfg.taskbar.clone(),
            theme: cfg.active_theme().clone(),
            dev: dev.clone(),
            tx: tx.clone(),
            text: TextCache::default(),
            bars: Vec::new(),
            handles: Vec::new(),
            marker: None,
            keeper: None,
            watchdog: None,
            explorer: None,
            explorer_looks: 0,
            dead_looks: 0,
            work_guard: workarea::Guard::default(),
            held: Vec::new(),
            kept: Vec::new(),
            hover: None,
            mic: mic_muted(),
            sound: speaker(),
            lang: shown_lang(cfg.taskbar.language),
            battery: crate::controls::system::battery(),
            quick_was_open: false,
            start_was_open: false,
            search_was_open: false,
            net: net::link(),
            speed: None,
            live: None,
            power: Vec::new(),
            tasks: TaskList::new(),
            front: None,
            lang_target: 0,
            watching: None,
            icons: icons::IconCache::default(),
            flyout: None,
            last_close: None,
            apps_modal: None,
            last_apps_close: None,
            snap_modal: None,
            last_snap_close: None,
            tray_menu: None,
            fading: Vec::new(),
            tray: None,
            tray_view: traybar::TrayView::default(),
            tip: tip::Tip::default(),
            peek: None,
            aim: None,
            aim_wait: None,
            badges: badges::Badges::default(),
            screens: HashMap::new(),
            press: None,
            flyout_press: None,
            over: drop::DragOver::default(),
            number_keys: None,
            snow_timer_on: false,
            topmost_watch: None,
        };
        if mode == Mode::Real {
            h.watchdog = super::watchdog::spawn().map_err(|e| log::debug(&format!("taskbar: {e}"))).ok();
            h.marker = explorer::hide().map_err(|e| log::debug(&format!("taskbar: {e}"))).ok();
            h.keeper = h.marker.and_then(|_| explorer::Keeper::start());
        }
        h.explorer = explorer::explorer_main_tray().map(|t| t.0 as isize);
        super::desktop_hide::sync(h.cfg.clean_desktop);
        h.add_bars(geometry::wanted_monitors(&monitors::enumerate(), h.cfg.monitors));
        if h.bars.is_empty() {
            log::debug("taskbar: no bar could be created; leaving Windows' taskbar as it was");
            return None;
        }
        h.keep_space();
        h.load_pins();
        h.watch_tasks();
        for w in winwatch::enum_tasks() {
            h.tasks.upsert(w);
        }
        h.tasks.set_active(winwatch::foreground());
        log::debug(&format!("taskbar: watching windows, {} buttons", h.tasks.groups().len()));
        h.start_tray();
        NOTES.with_borrow(|n| h.badges.update(n));
        h.redraw_all();
        h.refresh_hiding();
        h.arm_clock();
        h.arm_live_speed();
        h.sync_snow_timer();
        h.watch_power();
        Some(h)
    }

    pub(super) fn bar_index(&self, hwnd: HWND) -> Option<usize> {
        self.bars.iter().position(|b| b.hwnd == hwnd)
    }
}

impl Drop for Host {
    /// Takes the bars down; in Real mode gives Windows' bar back, then
    /// ends the watchdog.
    fn drop(&mut self) {
        self.number_keys = None;
        self.tray = None;
        self.tip.hide();
        self.peek = None;
        self.flyout = None;
        self.apps_modal = None;
        self.snap_modal = None;
        self.fading.clear();
        self.handles.clear();
        self.unwatch_power();
        if let Some(w) = self.watching.take() {
            winwatch::stop(HWND(w as *mut _));
            SHELL_MSG.set(0);
        }
        self.bars.clear();
        self.keeper = None;
        self.tx.send(AppEvent::WorkArea);
        if self.mode == Mode::Real
            && let Some(m) = self.marker.take().or_else(explorer::read_marker)
        {
            explorer::restore(&m, &self.held);
        }
        super::desktop_hide::restore_if_marked();
        self.watchdog = None;
    }
}
