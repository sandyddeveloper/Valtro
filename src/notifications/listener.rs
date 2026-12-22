//! Reads the notifications Windows holds (needs package identity: see
//! setup/identity.rs). Runs on its own thread; the UI gets the
//! full list as `AppEvent::Notifications` whenever it changes.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::store::NotifItem;
use super::toast_xml;
use crate::events::{AppEvent, EventSender};
use crate::log;

/// Fallback poll period when Windows won't send change events to this app.
const POLL_MS: u64 = 3000;
/// 100 ns ticks between 1601-01-01 and 1970-01-01.
const EPOCH_DIFF_TICKS: i64 = 116_444_736_000_000_000;

/// Whether this process runs with a package identity (the sparse package).
pub fn has_package_identity() -> bool {
    let mut len = 0u32;
    unsafe { GetCurrentPackageFullName(&mut len, None) == ERROR_INSUFFICIENT_BUFFER }
}

/// A WinRT `DateTime` (100 ns since 1601) as Unix milliseconds.
pub fn winrt_time_to_unix_ms(universal: i64) -> i64 {
    (universal - EPOCH_DIFF_TICKS) / 10_000
}

/// A toast's text lines as (title, body): the first line, then the rest.
pub fn split_text(lines: &[String]) -> (String, String) {
    let mut it = lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty());
    let title = it.next().unwrap_or_default().to_string();
    let body = it.collect::<Vec<_>>().join("\n");
    (title, body)
}

enum Cmd {
    /// Island visible and not paused (poll) or not (sleep).
    Active(bool),
    Refresh,
    Dismiss(u32),
    DismissAll,
    /// The tab was switched off. Windows' change events hold a sender too, so
    /// the channel doesn't end by itself.
    Stop,
}

/// Handle to the listener thread; dropping it stops the thread.
pub struct Listener {
    cmd: Sender<Cmd>,
}

impl Listener {
    pub fn start(tx: EventSender) -> Listener {
        let (cmd, rx) = channel();
        let refresh = cmd.clone();
        let spawned = std::thread::Builder::new().name("notifications".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            if let Err(e) = run(&tx, &rx, refresh) {
                log::debug(&format!("notifications listener stopped: {e}"));
            }
        });
        if let Err(e) = spawned {
            log::debug(&format!("notifications thread failed to start: {e}"));
        }
        Listener { cmd }
    }

    pub fn set_active(&self, on: bool) {
        let _ = self.cmd.send(Cmd::Active(on));
    }

    pub fn dismiss(&self, id: u32) {
        let _ = self.cmd.send(Cmd::Dismiss(id));
    }

    pub fn dismiss_all(&self) {
        let _ = self.cmd.send(Cmd::DismissAll);
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.cmd.send(Cmd::Stop);
    }
}

fn run(tx: &EventSender, rx: &Receiver<Cmd>, refresh: Sender<Cmd>) -> windows::core::Result<()> {
    let l = UserNotificationListener::Current()?;
    let status = l.RequestAccessAsync()?.join()?;
    if status != UserNotificationListenerAccessStatus::Allowed {
        tx.send(AppEvent::NotificationAccess(false));
        return Ok(());
    }
    tx.send(AppEvent::NotificationAccess(true));
    // Change events are the cheap path; many desktop apps don't get them,
    // so fall back to polling while the island is on screen.
    let handler = TypedEventHandler::new(move |_, _| {
        let _ = refresh.send(Cmd::Refresh);
        Ok(())
    });
    let events = l.NotificationChanged(&handler).ok();
    serve(&l, tx, rx, events.is_some());
    if let Some(token) = events {
        let _ = l.RemoveNotificationChanged(token);
    }
    Ok(())
}

/// Keeps the UI's list up to date until the handle is dropped.
fn serve(l: &UserNotificationListener, tx: &EventSender, rx: &Receiver<Cmd>, events: bool) {
    log::debug(&format!("notifications: change events {}", if events { "on" } else { "off, polling" }));
    let mut active = true;
    let mut last = 0u64;
    let mut send = |l: &UserNotificationListener| match read_all(l) {
        Ok(items) => {
            let h = digest(&items);
            if h != last {
                last = h;
                tx.send(AppEvent::Notifications(items));
            }
        }
        Err(e) => log::debug(&format!("notifications read failed: {e}")),
    };
    send(l);
    while let Some(cmd) = next(rx, (active && !events).then_some(Duration::from_millis(POLL_MS))) {
        match cmd {
            Cmd::Active(on) => {
                active = on;
                if !on {
                    continue;
                }
            }
            Cmd::Dismiss(id) => {
                if let Err(e) = l.RemoveNotification(id) {
                    log::debug(&format!("dismiss failed: {e}"));
                }
            }
            Cmd::DismissAll => {
                if let Err(e) = l.ClearNotifications() {
                    log::debug(&format!("dismiss all failed: {e}"));
                }
            }
            Cmd::Refresh | Cmd::Stop => {}
        }
        send(l);
    }
}

/// What to do next: look again when `wait` is over, or nothing more.
fn next(rx: &Receiver<Cmd>, wait: Option<Duration>) -> Option<Cmd> {
    let got = match wait {
        Some(w) => rx.recv_timeout(w),
        None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
    };
    match got {
        Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => None,
        Ok(c) => Some(c),
        Err(RecvTimeoutError::Timeout) => Some(Cmd::Refresh),
    }
}

fn read_all(l: &UserNotificationListener) -> windows::core::Result<Vec<NotifItem>> {
    let list = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut out = Vec::new();
    for n in list {
        match to_item(&n) {
            Ok(i) => out.push(i),
            Err(e) => log::debug(&format!("notification skipped: {e}")),
        }
    }
    Ok(out)
}

fn split_attribution(lines: &[String]) -> (String, String, String) {
    let clean: Vec<&str> = lines.iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    if clean.is_empty() {
        return (String::new(), String::new(), String::new());
    }
    let title = clean[0].to_string();
    let rest = &clean[1..];
    if rest.len() >= 2 && looks_like_domain(rest[rest.len() - 1]) {
        return (title, rest[..rest.len() - 1].join("\n"), rest[rest.len() - 1].to_string());
    }
    (title, rest.join("\n"), String::new())
}

fn looks_like_domain(s: &str) -> bool {
    !s.contains(' ') && s.contains('.') && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '/'))
}

fn to_item(n: &UserNotification) -> windows::core::Result<NotifItem> {
    let info = n.AppInfo()?;
    let app = info.DisplayInfo().and_then(|d| d.DisplayName()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let aumid = info.AppUserModelId().map(|s| s.to_string_lossy()).unwrap_or_default();
    // Note: in `windows` 0.101, `UserNotification.Notification()` exposes only `Visual`
    // (`NotificationBinding` text + hints), not raw `Data::Xml::Dom::XmlDocument` XML.
    let binding = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?).ok();
    let (mut lines, mut hero_uri, mut logo_uri, mut xml_actions, mut hint_attr) = (Vec::new(), None, None, Vec::new(), String::new());
    if let Some(b) = &binding {
        if let Ok(hints) = b.Hints() {
            for pair in hints {
                let (Ok(k), Ok(v)) = (pair.Key(), pair.Value()) else { continue };
                let (ks, vs) = (k.to_string_lossy().to_ascii_lowercase(), v.to_string_lossy());
                if vs.contains("<toast") || vs.contains("<visual") {
                    let p = toast_xml::parse_toast_xml(&vs);
                    hero_uri = hero_uri.or(p.hero_uri);
                    logo_uri = logo_uri.or(p.logo_uri);
                    xml_actions.extend(p.actions.into_iter().map(|a| a.content));
                } else if (ks.contains("hero") || ks == "image") && hero_uri.is_none() && !vs.trim().is_empty() {
                    hero_uri = Some(vs);
                } else if ks.contains("logo") && logo_uri.is_none() && !vs.trim().is_empty() {
                    logo_uri = Some(vs);
                }
            }
        }
        if let Ok(els) = b.GetTextElements() {
            for t in els {
                let Ok(txt) = t.Text() else { continue };
                let s = txt.to_string_lossy();
                let is_attr = t.Hints().ok().and_then(|h| h.Lookup(&windows::core::HSTRING::from("placement")).ok())
                    .is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case("attribution"));
                if is_attr && hint_attr.is_empty() && !s.trim().is_empty() { hint_attr = s.trim().into(); } else { lines.push(s); }
            }
        }
    }
    let (title, body, split_attr) = split_attribution(&lines);
    let attribution = if !hint_attr.is_empty() { hint_attr } else { split_attr };
    let at_ms = winrt_time_to_unix_ms(n.CreationTime()?.universal_time);
    let actions = if !xml_actions.is_empty() { xml_actions } else { toast_xml::build_default_actions(&app, &title, &body, &attribution) };
    Ok(NotifItem { id: n.Id()?, aumid, app, title, body, at_ms, attribution, hero_uri, logo_uri, actions })
}

fn digest(items: &[NotifItem]) -> u64 {
    let mut h = DefaultHasher::new();
    for i in items {
        (i.id, &i.title, &i.body, &i.attribution, &i.hero_uri, &i.logo_uri, &i.actions).hash(&mut h);
    }
    h.finish().max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winrt_time_converts_to_unix_ms() {
        assert_eq!(winrt_time_to_unix_ms(EPOCH_DIFF_TICKS), 0);
        assert_eq!(winrt_time_to_unix_ms(EPOCH_DIFF_TICKS + 15_000), 1);
    }

    #[test]
    fn reading_ends_with_the_handle_although_windows_still_holds_a_sender() {
        let (cmd, rx) = channel();
        let windows = cmd.clone();
        let l = Listener { cmd };
        l.dismiss(7);
        drop(l);
        let soon = Some(Duration::from_millis(1));
        assert!(matches!(next(&rx, soon), Some(Cmd::Dismiss(7))));
        assert!(next(&rx, soon).is_none());
        drop(windows);
    }

    #[test]
    fn first_text_line_is_the_title_rest_is_body() {
        let l = ["  Anna ".to_string(), "".into(), "Lunch?".into(), "At 1".into()];
        assert_eq!(split_text(&l), ("Anna".into(), "Lunch?\nAt 1".into()));
        assert_eq!(split_text(&[]), (String::new(), String::new()));
    }
}
