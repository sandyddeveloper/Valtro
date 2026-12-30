//! Coordinates background lifecycle & closed-pill/Sidebar sync for
//! Eye Care, Downloads/Explorer Copy watch, Markets ticker, and GitHub CI.

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::events::AppEvent;
use crate::panels::CountdownView;
use crate::screentime::watch as st_watch;
use crate::sound;
use crate::tools::transfers::{DownloadWatch, TransferHud, downloads_dir, has_explorer_window, open_file, read_explorer_copy};
use crate::widgets::eyecare::{EyeAction, EyeCareTracker, EyeCareView, eye_break_popup, hydration_popup};
use crate::{monitors, sidebar};

use super::App;
use super::constants::{TIMER_EYECARE, TIMER_SUITE};
use super::pill_suite::SuitePillInput;

#[derive(Default)]
pub(super) struct SuiteController {
    pub eye: EyeCareTracker,
    pub eye_view: Option<EyeCareView>,
    pub eye_timer_on: bool,
    pub suite_timer_on: bool,
    pub dl_watch: Option<DownloadWatch>,
    pub download: Option<TransferHud>,
    pub dl_dismissed: bool,
    pub markets_chip: Option<String>,
    pub ci_chip: Option<(String, bool)>,
    pub last_ci_ms: u64,
    pub last_mkt_ms: u64,
    pub more_open: bool,
    pub more_panels: Vec<Box<dyn crate::panels::Panel>>,
    pub more_active: usize,
}

impl App {
    pub(super) fn showing_more_top(&self) -> bool {
        self.suite.more_open && !self.suite.more_panels.is_empty()
    }

    pub(super) fn more_lit(&self) -> bool {
        self.showing_more_top() || (self.cfg.current.sidebar.more_opens == crate::config::MoreTarget::Sidebar && sidebar::is_open())
    }

    pub(super) fn active_panel(&self) -> &dyn crate::panels::Panel {
        if self.showing_more_top() { self.suite.more_panels[self.suite.more_active].as_ref() } else { self.panels[self.active].as_ref() }
    }

    pub(super) fn active_panel_mut(&mut self) -> &mut dyn crate::panels::Panel {
        if self.suite.more_open && !self.suite.more_panels.is_empty() {
            self.suite.more_panels[self.suite.more_active].as_mut()
        } else {
            self.panels[self.active].as_mut()
        }
    }

    pub(super) fn sync_more_panels(&mut self) {
        use crate::config::{MoreTarget, WidgetPlace};
        use crate::panels::PanelId;
        let s = &self.cfg.current.sidebar;
        let mut want: Vec<PanelId> = if s.more_opens != MoreTarget::Topbar { Vec::new() } else { [(s.vitals, PanelId::Vitals), (s.network, PanelId::Network), (s.markets, PanelId::Markets), (s.bluetooth, PanelId::BtGrid), (s.eyecare, PanelId::EyeCare), (s.dev, PanelId::Dev)].into_iter().filter(|(p, _)| *p != WidgetPlace::Off).map(|(_, id)| id).collect() };
        if s.more_opens == MoreTarget::Topbar {
            for name in crate::config::PANELS {
                if let Some(id) = PanelId::from_config_name(name) && !self.panels.iter().any(|p| p.id() == id) && !want.contains(&id) { want.push(id); }
            }
        }
        let cur: Vec<PanelId> = self.suite.more_panels.iter().map(|p| p.id()).collect();
        if want != cur {
            let active_id = cur.get(self.suite.more_active).copied();
            let mut old = std::mem::take(&mut self.suite.more_panels);
            self.suite.more_panels = want.into_iter().map(|id| match old.iter().position(|p| p.id() == id) {
                Some(i) => old.swap_remove(i),
                None => super::config_sync::make_panel(id, &self.tx),
            }).collect();
            self.suite.more_active = active_id.and_then(|id| self.suite.more_panels.iter().position(|p| p.id() == id)).unwrap_or(0);
        }
        if self.suite.more_panels.is_empty() { self.suite.more_open = false; }
    }

    pub(super) fn sync_more_config(&mut self) {
        let hwnd = self.tx.hwnd();
        for p in self.suite.more_panels.iter_mut() {
            let mut ctx = crate::panels::Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev };
            p.on_event(&AppEvent::ConfigChanged, &mut ctx);
        }
    }

    pub(super) fn toggle_more(&mut self) {
        if !self.cfg.current.sidebar.has_more_widgets() {
            crate::settings::window::open(&self.dev);
            return;
        }
        if self.cfg.current.sidebar.more_opens == crate::config::MoreTarget::Sidebar {
            if self.showing_more_top() {
                self.with_active(|p, ctx| p.on_close(ctx));
                self.suite.more_open = false;
            }
            sidebar::toggle_from_pill();
            self.redraw();
            return;
        }
        self.with_active(|p, ctx| p.on_close(ctx));
        self.scroll_ctl.reset_on_tab_change();
        self.suite.more_open = !self.suite.more_open;
        self.with_active(|p, ctx| p.on_open(ctx));
        self.redraw();
    }

    pub(super) fn select_more(&mut self, id: crate::panels::PanelId) {
        if id == crate::panels::PanelId::Notes { self.open_notes_modal(); return; }
        let Some(idx) = self.suite.more_panels.iter().position(|p| p.id() == id) else { return };
        if self.suite.more_open && self.suite.more_active == idx { return; }
        self.with_active(|p, ctx| p.on_close(ctx));
        self.scroll_ctl.reset_on_tab_change();
        self.suite.more_active = idx;
        self.suite.more_open = true;
        self.with_active(|p, ctx| p.on_open(ctx));
        self.redraw();
    }

    pub(super) fn sync_suite_sources(&mut self) {
        self.sync_more_panels();
        let cfg = &self.cfg.current;
        sidebar::sync(cfg, &self.dev, &self.tx, self.monitor.clone(), self.target_rect);
        crate::todo::sticky::sync(cfg, &self.dev, &self.tx, self.monitor.clone(), self.target_rect);
        crate::notes::desktop_modal::sync(cfg, &self.dev, &self.tx, self.monitor.clone(), self.target_rect);
        crate::update::whats_new::sync(cfg, &self.dev, &self.tx, self.monitor.clone(), self.target_rect);
        crate::widgets::new_year::sync(cfg, &self.dev, self.monitor.clone(), self.paused || self.suspended);
        crate::notifications::toast_host::sync(cfg, &self.dev, &self.tx, self.monitor.clone());
        let take_over = cfg.notifications.enabled && cfg.notifications.custom_toasts && cfg.notifications.replace_windows_banners && crate::notifications::listener::has_package_identity();
        crate::notifications::banner_takeover::sync(take_over);
        let dl_on = cfg.island.pill_downloads;
        if dl_on && self.suite.dl_watch.is_none() && let Some(dir) = downloads_dir() {
            self.suite.dl_watch = Some(DownloadWatch::start(dir, self.tx.clone()));
        } else if !dl_on {
            self.suite.dl_watch = None;
            self.suite.download = None;
        }
        let eye_on = cfg.eyecare.enabled && !self.paused && !self.suspended;
        let eye_interval = if self.suite.eye_view.as_ref().is_some_and(|v| v.in_break) { 1000 } else { 5000 };
        if eye_on {
            unsafe { SetTimer(Some(self.hwnd()), TIMER_EYECARE, eye_interval, None); }
            self.suite.eye_timer_on = true;
        } else if self.suite.eye_timer_on {
            self.suite.eye_timer_on = false;
            unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_EYECARE); }
        }
        let bg_pill = (dl_on || cfg.island.pill_ci || cfg.island.pill_markets) && !self.paused && !self.suspended;
        if bg_pill && !self.suite.suite_timer_on {
            self.suite.suite_timer_on = true;
            unsafe { SetTimer(Some(self.hwnd()), TIMER_SUITE, 3000, None); }
        } else if !bg_pill && self.suite.suite_timer_on {
            self.suite.suite_timer_on = false;
            unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_SUITE); }
        }
    }

    pub(super) fn on_eyecare_timer(&mut self) {
        let now = Self::now_ms();
        let busy = st_watch::playing() || monitors::game_holds_screen() || self.privacy.any_active();
        let cfg = self.cfg.current.eyecare.clone();
        let out = self.suite.eye.step(&cfg, now, st_watch::idle_ms(), busy);
        let view = self.suite.eye.view(&cfg);
        self.suite.eye_view = Some(view.clone());
        let tx_view = AppEvent::EyeView(view);
        sidebar::on_event(&tx_view);
        self.route_to_panels(&tx_view);
        if out.eye_break_started {
            let s = &self.cfg.current.sounds;
            sound::play_once(&s.timer_tone, &s.timer_custom, s.volume);
            self.push_popup(eye_break_popup(cfg.break_sec));
            self.sync_suite_sources();
        } else if out.eye_break_finished {
            let s = &self.cfg.current.sounds;
            sound::play_once(&s.timer_tone, &s.timer_custom, s.volume);
            self.sync_suite_sources();
        }
        if out.hydration_due {
            self.push_popup(hydration_popup());
        }
        if out.changed {
            self.redraw();
        }
    }

    pub(super) fn on_suite_timer(&mut self) {
        if self.paused || self.suspended {
            return;
        }
        let pill_dl = self.cfg.current.island.pill_downloads;
        if pill_dl && (self.presence != crate::presence::Presence::Hidden || self.suite.download.is_some()) && has_explorer_window() {
            if let Some(exp) = read_explorer_copy() && self.suite.download.as_ref() != Some(&exp) {
                self.suite.download = Some(exp);
                self.redraw();
            }
        } else if let Some(TransferHud::Active { explorer: true, .. }) = &self.suite.download {
            self.suite.download = None;
            self.redraw();
        }
        let cfg = &self.cfg.current;
        let now = Self::now_ms();
        if cfg.island.pill_ci && !cfg.dev.repos.is_empty() {
            let interval = if self.suite.ci_chip.as_ref().is_some_and(|(_, b)| *b) { 20_000 } else { 150_000 };
            if self.suite.last_ci_ms == 0 || now.saturating_sub(self.suite.last_ci_ms) >= interval {
                self.suite.last_ci_ms = now;
                let (repos, tok, tx) = (cfg.dev.repos.clone(), cfg.dev.github_token.clone(), self.tx.clone());
                crate::net::spawn("pill-ci", move || tx.send(AppEvent::GitHubCi(crate::dev::github_ci::fetch_repos(&repos, &tok))));
            }
        }
        if cfg.island.pill_markets && (!cfg.markets.tickers.is_empty() || !cfg.markets.sports.is_empty()) {
            let interval = u64::from(cfg.markets.refresh_sec.max(30)) * 1000;
            if self.suite.last_mkt_ms == 0 || now.saturating_sub(self.suite.last_mkt_ms) >= interval {
                self.suite.last_mkt_ms = now;
                let (t, s, tx) = (cfg.markets.tickers.clone(), cfg.markets.sports.clone(), self.tx.clone());
                crate::net::spawn("pill-mkt", move || tx.send(AppEvent::Markets(crate::network::markets::fetch_all(&t, &s))));
            }
        }
    }

    pub(super) fn handle_suite_event(&mut self, e: &AppEvent) -> bool {
        sidebar::on_event(e);
        match e {
            AppEvent::DownloadHud(h) => {
                if h.is_some() { self.suite.dl_dismissed = false; }
                let changed = &self.suite.download != h;
                self.suite.download = h.clone();
                if changed { self.redraw(); }
                true
            }
            AppEvent::Markets(m) => {
                self.suite.markets_chip = m.pill_summary();
                if self.cfg.current.island.pill_markets { self.redraw(); }
                self.route_to_panels(e);
                true
            }
            AppEvent::GitHubCi(ci) => {
                self.suite.ci_chip = ci.runs.first().map(|r| (r.summary(), r.is_building()));
                if self.cfg.current.island.pill_ci { self.redraw(); }
                self.route_to_panels(e);
                true
            }
            AppEvent::PickedColor(r, g, b) => {
                let hex = format!("#{r:02X}{g:02X}{b:02X}");
                let _ = crate::clipboard::watch::write(self.hwnd(), crate::clipboard::watch::Payload::Text(&hex));
                self.note('\u{EF3C}', &hex, &format!("rgb({r}, {g}, {b}) copied"));
                self.route_to_panels(e);
                true
            }
            AppEvent::NetPing(_) | AppEvent::PublicIp(_) | AppEvent::NetNotice(_) | AppEvent::BtGrid(_) | AppEvent::BtGridNotice(_) | AppEvent::DevPorts(_) => { self.route_to_panels(e); true }
            AppEvent::EyeAction(act) => {
                let cfg = &self.cfg.current.eyecare;
                match act { EyeAction::StartBreak => self.suite.eye.start_break_now(cfg), EyeAction::Snooze5m => self.suite.eye.snooze_5m(cfg), EyeAction::DismissBreak | EyeAction::Reset => self.suite.eye.reset() }
                self.sync_suite_sources();
                self.on_eyecare_timer();
                true
            }
            AppEvent::SidebarMerged => {
                if self.size != crate::layout::SizeClass::Expanded {
                    let sz = windows::Foundation::Numerics::Vector2 { x: self.target_rect.width().max(120) as f32, y: self.target_rect.height().max(32) as f32 };
                    let _ = self.visual.pulse_merge(sz);
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn suite_pill_input(&self) -> SuitePillInput {
        SuitePillInput {
            note: self.panels.iter().find_map(|p| p.pinned_note()),
            download: (!self.suite.dl_dismissed).then(|| self.suite.download.clone()).flatten(),
            ci: self.suite.ci_chip.clone(),
            markets: self.suite.markets_chip.clone(),
        }
    }

    pub(super) fn eyecare_countdown(&self) -> Option<CountdownView> {
        let v = self.suite.eye_view.as_ref()?;
        (v.in_break || (v.enabled && self.cfg.current.island.pill_eyecare)).then(|| v.countdown_view())
    }

    pub(super) fn handle_suite_pill_click(&mut self, act: &crate::ui::hit::Action) -> bool {
        use crate::ui::hit::Action;
        match act {
            Action::DownloadOpen(p) => { open_file(p); self.suite.dl_dismissed = true; self.redraw(); true }
            Action::DownloadDismiss => { self.suite.dl_dismissed = true; self.redraw(); true }
            Action::Note(n) => {
                let hwnd = self.tx.hwnd();
                if let Some(pnl) = self.panels.iter_mut().find(|p| p.id() == crate::panels::PanelId::Notes) {
                    pnl.on_action(&Action::Note(n.clone()), &mut crate::panels::Ctx { cfg: &self.cfg.current, tx: &self.tx, hwnd, dev: &self.dev });
                    self.redraw();
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}
