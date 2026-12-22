//! Access state, popup filtering, unread counters, and action handlers for `NotifPanel`.

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::banner_takeover;
use super::panel::{NotifPanel, NotifTab};
use super::store::{NotifItem, is_muted, muted_with};
use super::toast_host;
use super::windows_settings::{self, Allowed};
use crate::events::AppEvent;
use crate::panels::Ctx;
use crate::popups::PopupKind;
use crate::setup::identity;

const CLEAR_CONFIRM_MS: u64 = 3000;
/// The badge on the closed island counts at most this many (#73).
const BADGE_MOST: usize = 9;

/// Where the panel stands with Windows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Access {
    /// The exe has no package identity yet.
    NoIdentity,
    /// It is getting one.
    SettingUp,
    Waiting,
    Denied,
    Allowed,
}

/// Items that should pop up: new since the last list, not muted, and only
/// after the first list (what was already there at start isn't news).
/// `banner`: whether Windows lets the item's app show banners.
pub fn new_popups<'a>(
    known: &HashSet<u32>,
    items: &'a [NotifItem],
    muted: &[String],
    primed: bool,
    banner: &dyn Fn(&NotifItem) -> bool,
) -> Vec<&'a NotifItem> {
    if !primed {
        return Vec::new();
    }
    items
        .iter()
        .filter(|i| !known.contains(&i.id) && !is_muted(&i.app, muted) && banner(i))
        .collect()
}

/// Unread notifications after `fresh` new ones: they add up while the tab
/// is closed, and are all seen while it is open.
pub(super) fn unread_after(unread: usize, fresh: usize, open: bool) -> usize {
    if open { 0 } else { unread + fresh }
}

/// The small count on the closed island; none while all are read.
pub(super) fn unread_badge(n: usize) -> Option<String> {
    match n {
        0 => None,
        n if n > BADGE_MOST => Some(format!("{BADGE_MOST}+")),
        n => Some(n.to_string()),
    }
}

pub(super) fn now_unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

impl NotifPanel {
    pub(super) fn is_clear_armed(&self) -> bool {
        self.clear_armed.is_some_and(|t| tick_ms().saturating_sub(t) <= CLEAR_CONFIRM_MS)
    }

    pub(super) fn take_list(&mut self, items: &[NotifItem], ctx: &Ctx) {
        // What was turned off in Windows stays off here too.
        let mut looked: HashMap<String, Allowed> = HashMap::new();
        let mut allowed = |i: &NotifItem| {
            *looked.entry(i.aumid.clone()).or_insert_with(|| windows_settings::for_app(&i.aumid))
        };
        let kept: Vec<NotifItem> = items.iter().filter(|i| allowed(i) != Allowed::Nothing).cloned().collect();
        let without = ctx.cfg.notifications.without_banners || ctx.cfg.notifications.replace_windows_banners;
        let banners: HashSet<u32> = kept
            .iter()
            .filter(|i| windows_settings::pops(allowed(i), without))
            .map(|i| i.id)
            .collect();
        let items = &kept[..];
        if ctx.cfg.notifications.replace_windows_banners {
            for i in items {
                banner_takeover::suppress_app_if_active(&i.aumid);
            }
        }
        let known: HashSet<u32> = self.store.items.iter().map(|i| i.id).collect();
        let fresh = new_popups(&known, items, &ctx.cfg.notifications.muted_apps, self.primed, &|i| {
            banners.contains(&i.id)
        });
        if ctx.cfg.notifications.keep_history {
            let max_h = ctx.cfg.notifications.clamped_history();
            for i in &fresh {
                self.history.record((*i).clone(), max_h);
            }
        }
        let paused_fs = ctx.cfg.notifications.pause_in_fullscreen && crate::monitors::game_holds_screen();
        if ctx.cfg.notifications.custom_toasts {
            if !paused_fs {
                for i in &fresh {
                    toast_host::push((*i).clone());
                }
            }
        } else if ctx.cfg.popups.notifications {
            self.popups.extend(fresh.iter().map(|i| PopupKind::Notification {
                app: i.app.clone(),
                title: i.title.clone(),
                aumid: i.aumid.clone(),
            }));
        }
        self.unread = unread_after(self.unread, fresh.len(), self.is_open);
        let ids: HashSet<u32> = items.iter().map(|i| i.id).collect();
        self.store.sync(&ids);
        for i in items {
            self.store.upsert(i.clone());
        }
        self.primed = true;
    }

    /// Opens the app that sent `id`, which is then read: it leaves the list,
    /// as in Windows' notification centre (#73).
    pub(super) fn open(&mut self, id: u32) {
        let aumid = self.store.items.iter().chain(self.history.items.iter()).find(|i| i.id == id).map(|i| i.aumid.clone());
        if let Some(a) = aumid.filter(|s| !s.is_empty()) {
            // Checked and opened as a shell item, never as an explorer.exe command line.
            crate::taskbar::pins::launch_app(&a);
        }
        if self.tab == NotifTab::Live {
            self.dismiss(id);
        }
    }

    pub(super) fn dismiss(&mut self, id: u32) {
        self.store.remove(id);
        if let Some(l) = &self.listener {
            l.dismiss(id);
        }
    }

    pub(super) fn mute(&self, id: u32, ctx: &Ctx) -> bool {
        let Some(app) = self.store.items.iter().chain(self.history.items.iter()).find(|i| i.id == id).map(|i| i.app.clone()) else {
            return false;
        };
        let list = muted_with(&ctx.cfg.notifications.muted_apps, &app);
        if let Err(e) = crate::settings::edit::save_key(
            "notifications",
            "muted_apps",
            &crate::settings::edit::toml_array(&list),
        ) {
            crate::log::debug(&format!("mute failed: {e}"));
        }
        true
    }

    pub(super) fn start_setup(&mut self, ctx: &Ctx) {
        self.access = Access::SettingUp;
        let tx = ctx.tx.clone();
        crate::net::spawn("identity", move || {
            let exe = std::env::current_exe().unwrap_or_default();
            tx.send(AppEvent::Identity(identity::register(exe.parent().unwrap_or(&exe), true)));
        });
    }

    pub(super) fn dismiss_all(&mut self) {
        if !self.is_clear_armed() {
            self.clear_armed = Some(tick_ms());
            return;
        }
        self.clear_armed = None;
        if self.tab == NotifTab::History {
            self.history.clear();
            return;
        }
        self.store.clear();
        if let Some(l) = &self.listener {
            l.dismiss_all();
        }
    }
}
