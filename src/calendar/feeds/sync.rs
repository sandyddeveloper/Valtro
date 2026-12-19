//! Background calendar fetching and upcoming-event notification ticker.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Check;
use super::store::{apply, state};
use crate::calendar::dates::Day;
use crate::calendar::ics::{self, Event};
use crate::calendar::remind;
use crate::calendar::words::DAY_MIN;
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::{self, Net};

/// How often the events are fetched again.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// How often the clock is looked at for the notes before events.
const LOOK: Duration = Duration::from_secs(20);
/// The note comes this long before an event (minutes).
pub const NOTE_BEFORE: i64 = 10;
/// The days kept, around today.
const DAYS_BACK: i64 = 62;
const DAYS_ON: i64 = 400;
/// A larger calendar file is refused.
const MOST_BYTES: u32 = 10 * 1024 * 1024;

/// Whether a note comes before events (`[calendar] notes`).
static NOTES: AtomicBool = AtomicBool::new(true);

pub fn set_notes(on: bool) {
    NOTES.store(on, Ordering::Relaxed);
}

/// Tells the fetching thread to fetch now.
static WAKE: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

/// Loads the calendars and fetches their events now and every half hour,
/// with a note `NOTE_BEFORE` minutes before each (see `set_notes`).
pub fn start(tx: EventSender) {
    if WAKE.get().is_some() {
        return;
    }
    let (wake, woken) = mpsc::channel();
    if WAKE.set(Mutex::new(wake)).is_err() {
        return;
    }
    net::spawn("calendars", move || run(&tx, &woken));
}

pub(super) fn wake() {
    if let Some(w) = WAKE.get() {
        let _ = w.lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
}

fn run(tx: &EventSender, woken: &Receiver<()>) {
    let mut fetched: Option<Instant> = None;
    let mut noted: HashSet<(i64, std::sync::Arc<str>)> = HashSet::new();
    loop {
        if fetched.is_none_or(|t| t.elapsed() >= EVERY) {
            fetch_all();
            fetched = Some(Instant::now());
            tx.send(AppEvent::CalendarsChanged);
        }
        if NOTES.load(Ordering::Relaxed) {
            let events: Vec<Event> = state().events.iter().map(|(_, e)| e.clone()).collect();
            for e in due(&events, remind::now(), &noted) {
                noted.insert((e.start, e.title.clone()));
                tx.send(AppEvent::EventSoon { what: e.title.chars().take(200).collect(), at: e.start });
            }
        }
        match woken.recv_timeout(LOOK) {
            Ok(()) => fetched = None,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Events that start within the next `NOTE_BEFORE` minutes and were not
/// noted yet (all-day ones never are).
pub(super) fn due<'a>(events: &'a [Event], now: i64, noted: &HashSet<(i64, std::sync::Arc<str>)>) -> Vec<&'a Event> {
    events
        .iter()
        .filter(|e| !e.all_day && e.start > now && e.start - now <= NOTE_BEFORE && !noted.contains(&(e.start, e.title.clone())))
        .collect()
}

/// The window of events kept: local minutes around today.
fn window() -> (i64, i64) {
    let today = Day::today().number();
    ((today - DAYS_BACK) * DAY_MIN, (today + DAYS_ON) * DAY_MIN)
}

fn local(t: chrono::DateTime<chrono::Utc>) -> chrono::NaiveDateTime {
    t.with_timezone(&chrono::Local).naive_local()
}

/// The calendar behind `link`: `Err` with why not.
pub(super) fn fetch(link: &str) -> Result<(Option<String>, Vec<Event>), Check> {
    let net = Net::new().map_err(|_| Check::NoAnswer)?;
    let bytes = net.bytes_up_to(link, MOST_BYTES).map_err(|_| Check::NoAnswer)?.ok_or(Check::NoAnswer)?;
    let text = String::from_utf8_lossy(&bytes);
    let (from, to) = window();
    let events = ics::read(&text, from, to, &local).ok_or(Check::NotCalendar)?;
    Ok((ics::name(&text), events))
}

fn fetch_all() {
    let feeds: Vec<(u64, String)> = state().feeds.iter().map(|f| (f.id, f.link.clone())).collect();
    let fetched = feeds
        .into_iter()
        .map(|(id, link)| {
            let found = fetch(&link).map(|(_, list)| list);
            if found.is_err() {
                // The link is secret: never in the log.
                log::debug(&format!("calendar {id} couldn't be read"));
            }
            (id, found)
        })
        .collect();
    apply(&mut state(), fetched);
}
