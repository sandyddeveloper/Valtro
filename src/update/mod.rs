//! Updates from the project's releases on GitHub: looked for every minute
//! in real time, verified, fetched with live progress, and installed cleanly.
//! The copy from the Microsoft Store does none of this: the Store updates it.

mod github;
pub mod offer;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::log;
use crate::net::{self, Net};
use crate::setup::install;
use crate::store::STORE;
use crate::window::tray::TrayCommand;
use offer::{Found, Offer};

pub const PAGE: &str = "https://github.com/sandyddeveloper/Valtro";
/// Where people can support the project with a coffee or a monthly amount.
pub const SPONSOR: &str = "https://github.com/sponsors/Rover1218";
/// Optional custom feed URL override set at build time for signed local feeds.
const CUSTOM_FEED: Option<&str> = option_env!("VALTRO_FEED");
const SETUP: &str = "Valtro-Setup.exe";
const EVERY: Duration = Duration::from_secs(60);
/// Wait briefly after sign-in/boot so networking is settled before first real-time check.
const FIRST: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Status {
    #[default]
    Unknown,
    Looking,
    Downloading { version: String, pct: Option<u8> },
    Latest,
    /// Fetched and verified; ready to install.
    Ready(Offer),
    Trouble,
}

thread_local! {
    /// The looking thread, and whether it looks by itself.
    static THREAD: RefCell<Option<(bool, Sender<()>)>> = const { RefCell::new(None) };
    static TO_APP: RefCell<Option<EventSender>> = const { RefCell::new(None) };
    static STATUS: RefCell<Status> = const { RefCell::new(Status::Unknown) };
    static LAST_CHECK: RefCell<Option<String>> = const { RefCell::new(None) };
    static AUTO_TRIED: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn folder() -> PathBuf {
    data_dir().join("update")
}

fn now_hm() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// Returns the local `HH:MM` timestamp of the last successful release check.
pub fn last_checked() -> Option<String> {
    LAST_CHECK.with_borrow(Clone::clone)
}

/// Returns true if auto-update hasn't already attempted `version` during this session.
pub fn should_auto_install(version: &str) -> bool {
    AUTO_TRIED.with_borrow(|v| v.as_deref() != Some(version))
}

/// Records that auto-update has attempted installing `version` in this session.
pub fn mark_auto_attempted(version: &str) {
    AUTO_TRIED.set(Some(version.to_string()));
}

/// UI thread: starts looking, or only when asked to (`by_itself` off).
pub fn sync(by_itself: bool, tx: &EventSender) {
    if STORE {
        return;
    }
    TO_APP.set(Some(tx.clone()));
    THREAD.with_borrow_mut(|t| {
        if t.as_ref().is_some_and(|(b, _)| *b == by_itself) {
            return;
        }
        let (ask, asked) = channel();
        let tx = tx.clone();
        net::spawn("update", move || run(&tx, &asked, by_itself));
        // The one before ends as its sender goes.
        *t = Some((by_itself, ask));
    });
}

/// Where things stand, for the Settings window.
pub fn status() -> Status {
    STATUS.with_borrow(Clone::clone)
}

/// The user wants to know now.
pub fn check_now() {
    if STORE {
        return crate::controls::system::open("ms-windows-store://downloadsandupdates");
    }
    let sent = THREAD.with_borrow(|t| t.as_ref().is_some_and(|(_, ask)| ask.send(()).is_ok()));
    if sent && !matches!(status(), Status::Ready(_) | Status::Downloading { .. }) {
        STATUS.set(Status::Looking);
        crate::settings::window::refresh();
    }
}

/// Triggers an immediate check only when status is still unknown or previously failed.
pub fn check_now_if_stale() {
    if !STORE && matches!(status(), Status::Unknown | Status::Trouble) {
        check_now();
    }
}

/// From the Settings window: the app is to do it.
pub fn ask_install() {
    TO_APP.with_borrow(|t| {
        if let Some(tx) = t {
            tx.send(AppEvent::Run(TrayCommand::Update));
        }
    });
}

/// News from the thread. True: an update has just become ready.
pub fn note(now: Status) -> bool {
    if matches!(now, Status::Latest | Status::Ready(_)) {
        LAST_CHECK.set(Some(now_hm()));
    }
    let was = STATUS.replace(now.clone());
    matches!(now, Status::Ready(_)) && was != now
}

/// What to say after looking: a fetched update stays there without a network.
fn after(found: Option<Status>, ready: &Option<Offer>) -> Status {
    match (found, ready) {
        (Some(s @ Status::Ready(_)), _) => s,
        (_, Some(o)) => Status::Ready(o.clone()),
        (Some(s), None) => s,
        (None, None) => Status::Trouble,
    }
}

fn run(tx: &EventSender, asked: &Receiver<()>, by_itself: bool) {
    let mut ready: Option<Offer> = None;
    let mut wait = FIRST;
    loop {
        let next = if by_itself {
            asked.recv_timeout(wait)
        } else {
            asked.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        if next == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        wait = EVERY;
        if ready.is_none() {
            tx.send(AppEvent::Update(Status::Looking));
        }
        let found = look(&ready, tx).inspect_err(|e| log::debug(&format!("update: {e}"))).ok();
        let now = after(found, &ready);
        if let Status::Ready(o) = &now {
            ready = Some(o.clone());
        }
        tx.send(AppEvent::Update(now));
    }
}

/// The setup that lies there, if it is still the one of `offer`.
fn fetched(offer: &Offer) -> Option<Vec<u8>> {
    std::fs::read(folder().join(SETUP)).ok().filter(|f| offer.matches(f))
}

/// Looks at the newest release, and fetches its setup with progress if it is newer.
fn look(ready: &Option<Offer>, tx: &EventSender) -> Result<Status, String> {
    let net = Net::new().map_err(|e| e.to_string())?;
    let found = match CUSTOM_FEED {
        Some(feed) => {
            let json = net.json(&format!("{feed}update.json")).map_err(|e| e.to_string())?.ok_or("no release to be found")?;
            offer::read(json, offer::current())
        }
        None => github::check_github_offer(&net, offer::current())?,
    };
    let offer = match found {
        Found::Latest => return Ok(Status::Latest),
        Found::Refused => return Err("the release couldn't be verified".into()),
        Found::Newer(o) => o,
    };
    if ready.as_ref() == Some(&offer) && fetched(&offer).is_some() {
        return Ok(Status::Ready(offer));
    }
    let fallback_url = CUSTOM_FEED.map(|f| format!("{f}{SETUP}"));
    let url = offer.download_url().or(fallback_url.as_deref()).ok_or("the release has no download link")?;
    let file = github::download_setup(&net, &offer, url, tx)?;
    std::fs::create_dir_all(folder())
        .and_then(|_| std::fs::write(folder().join(SETUP), file))
        .map_err(|e| e.to_string())?;
    Ok(Status::Ready(offer))
}

/// Starts the fetched setup; it waits for this program to end, takes its
/// place and starts it again.
pub fn install() -> Result<(), String> {
    let Status::Ready(offer) = status() else { return Err(tr("There is no update").into()) };
    // Once more: it has been lying there.
    let Some(file) = fetched(&offer) else {
        check_now();
        return Err(tr("The update is being fetched again").into());
    };
    // Outside our folder, which it works on.
    let setup = std::env::temp_dir().join(SETUP);
    std::fs::write(&setup, file).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("no folder")?;
    let from = folder().join("from.txt");
    let _ = std::fs::write(&from, env!("CARGO_PKG_VERSION"));
    install::start_setup(&setup, crate::setup::UPDATE, dir).inspect_err(|_| {
        // Nothing was tried, so the next start has nothing to report.
        let _ = std::fs::remove_file(&from);
    })
}

#[derive(Debug, PartialEq)]
pub enum Finished {
    /// This is the new version.
    New,
    /// The old one had to be started again.
    Not,
}

fn how_it_went(from: &str) -> Finished {
    if from.trim() == env!("CARGO_PKG_VERSION") { Finished::Not } else { Finished::New }
}

/// At the start: tidies up after an update; None: there was none.
pub fn finish() -> Option<Finished> {
    if STORE {
        return None;
    }
    if let Some(app) = data_dir().parent() {
        install::tidy(app);
    }
    let dir = folder();
    let from = std::fs::read_to_string(dir.join("from.txt")).ok()?;
    net::spawn("update-tidy", move || {
        // The setup that started us is about to end.
        for _ in 0..20 {
            let setup = std::env::temp_dir().join(SETUP);
            if (!setup.exists() || std::fs::remove_file(&setup).is_ok()) && std::fs::remove_dir_all(&dir).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        log::debug("update: its folder is still in use");
    });
    Some(how_it_went(&from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        let json = serde_json::from_str(offer::SIGNED).unwrap();
        let Found::Newer(o) = offer::read(json, [0, 0, 0]) else { panic!() };
        o
    }

    #[test]
    fn a_fetched_update_stays_without_a_network() {
        let o = offer();
        assert_eq!(after(None, &None), Status::Trouble);
        assert_eq!(after(None, &Some(o.clone())), Status::Ready(o.clone()));
        assert_eq!(after(Some(Status::Latest), &None), Status::Latest);
        assert_eq!(after(Some(Status::Ready(o.clone())), &None), Status::Ready(o));
    }

    #[test]
    fn the_same_version_again_means_it_didnt_work() {
        assert_eq!(how_it_went(concat!(env!("CARGO_PKG_VERSION"), "\r\n")), Finished::Not);
        assert_eq!(how_it_went("0.0.1"), Finished::New);
    }

    #[test]
    fn an_update_is_news_once() {
        let o = offer();
        assert!(!note(Status::Latest));
        assert!(note(Status::Ready(o.clone())));
        assert!(!note(Status::Ready(o)));
    }
}
