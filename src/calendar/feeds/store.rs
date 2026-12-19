//! Feed persistence, in-memory cache, colour allocation, and URL normalization.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::super::ics::Event;
use crate::calendar::dates::Day;
use crate::calendar::words::DAY_MIN;
use crate::clipboard::secret;
use crate::config::{Rgba, data_dir};
use crate::{kept, log};

pub(super) const MOST_FEEDS: usize = 8;
pub(super) const LONGEST_LINK: usize = 2048;

/// One colour per calendar, in turn.
pub(super) const COLOURS: [Rgba; 6] = [
    Rgba(0x4C, 0x9A, 0xFF, 0xFF),
    Rgba(0x34, 0xC7, 0x59, 0xFF),
    Rgba(0xFF, 0x9F, 0x0A, 0xFF),
    Rgba(0xFF, 0x5E, 0x8A, 0xFF),
    Rgba(0xB4, 0x7C, 0xFF, 0xFF),
    Rgba(0x30, 0xC8, 0xC8, 0xFF),
];

/// One calendar as kept on disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    name: String,
    /// The link, sealed.
    link: String,
    colour: usize,
}

/// One calendar followed.
#[derive(Clone, PartialEq)]
pub struct Feed {
    /// Its events are known by it, while the app runs.
    pub(super) id: u64,
    pub name: String,
    pub(super) link: String,
    pub colour: Rgba,
    pub(super) colour_index: usize,
    /// Events found the last time it was read; `None` before.
    pub count: Option<usize>,
}

/// Without the link: it is secret.
impl std::fmt::Debug for Feed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Feed")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("colour_index", &self.colour_index)
            .field("count", &self.count)
            .finish()
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(super) fn new_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Where adding a link stands, for Settings.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Check {
    #[default]
    Idle,
    Checking,
    Found { name: String, events: usize },
    /// Not a web link that starts with https:// or webcal://.
    NotALink,
    /// The page answered, but with something else (often a sign-in page:
    /// the link is the calendar's public one, not its secret one).
    NotCalendar,
    NoAnswer,
    Already,
    TooMany,
}

#[derive(Default)]
pub(super) struct State {
    /// The calendars were read from disk.
    pub(super) loaded: bool,
    pub(super) feeds: Vec<Feed>,
    /// Each with the id of the feed it came from.
    pub(super) events: Vec<(u64, Event)>,
    pub(super) check: Check,
}

pub(super) static STATE: Mutex<State> = Mutex::new(State { loaded: false, feeds: Vec::new(), events: Vec::new(), check: Check::Idle });

/// The calendars, read from disk the first time.
pub(super) fn state() -> std::sync::MutexGuard<'static, State> {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !s.loaded {
        s.feeds = load();
        s.loaded = true;
    }
    s
}

fn file() -> std::path::PathBuf {
    data_dir().join("calendars.json")
}

fn load() -> Vec<Feed> {
    let kept: Vec<Kept> = kept::load(&file());
    kept.into_iter()
        .filter_map(|k| {
            let link = secret::unseal(&k.link)?;
            Some(Feed {
                id: new_id(),
                name: k.name,
                link,
                colour: COLOURS[k.colour % COLOURS.len()],
                colour_index: k.colour,
                count: None,
            })
        })
        .collect()
}

pub(super) fn save(feeds: &[Feed]) {
    let kept: Vec<Kept> = feeds
        .iter()
        .filter_map(|f| {
            let link = secret::seal(&f.link);
            if link.is_none() {
                // Never the link itself.
                log::debug(&format!("sealing the link of calendar {} failed: it isn't kept", f.id));
            }
            Some(Kept { name: f.name.clone(), link: link?, colour: f.colour_index })
        })
        .collect();
    if let Err(e) = kept::save(&file(), &kept) {
        log::debug(&format!("keeping the calendars failed: {e}"));
    }
}

/// Takes in what was fetched: for calendars still followed only (one may
/// have been removed meanwhile), and one that couldn't be read keeps the
/// events it had.
pub(super) fn apply(s: &mut State, fetched: Vec<(u64, Result<Vec<Event>, Check>)>) {
    for (id, found) in fetched {
        let Ok(list) = found else { continue };
        let Some(feed) = s.feeds.iter_mut().find(|f| f.id == id) else { continue };
        feed.count = Some(list.len());
        s.events.retain(|(of, _)| *of != id);
        s.events.extend(list.into_iter().map(|e| (id, e)));
    }
}

/// Stops following calendar `i` and forgets its events, not the others'.
pub(super) fn drop_feed(s: &mut State, i: usize) -> bool {
    if i >= s.feeds.len() {
        return false;
    }
    let id = s.feeds.remove(i).id;
    s.events.retain(|(of, _)| *of != id);
    true
}

/// Whether one more calendar, behind `link`, can be followed.
pub(super) fn room_for(feeds: &[Feed], link: &str) -> Result<(), Check> {
    if feeds.iter().any(|f| f.link == link) {
        return Err(Check::Already);
    }
    if feeds.len() >= MOST_FEEDS {
        return Err(Check::TooMany);
    }
    Ok(())
}

/// The link as fetched: webcal:// is https://, and nothing else is taken.
pub fn normal_link(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.len() > LONGEST_LINK || t.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    let rest = ["https://", "webcal://", "webcals://"].iter().find_map(|p| lower.starts_with(p).then(|| &t[p.len()..]))?;
    (rest.contains('.') && !rest.starts_with('/')).then(|| format!("https://{rest}"))
}

/// A name for a calendar without one of its own, from where it comes.
pub fn name_from_link(link: &str) -> String {
    let host = link.trim_start_matches("https://").split(['/', '?']).next().unwrap_or("").to_ascii_lowercase();
    let name = if host.ends_with("google.com") {
        "Google Calendar"
    } else if host.contains("outlook") || host.ends_with("office365.com") || host.ends_with("live.com") {
        "Outlook"
    } else if host.ends_with("todoist.com") {
        "Todoist"
    } else {
        "Calendar"
    };
    name.into()
}

/// The first colour not taken yet (or the next in turn).
pub(super) fn free_colour(feeds: &[Feed]) -> usize {
    (0..COLOURS.len()).find(|c| feeds.iter().all(|f| f.colour_index != *c)).unwrap_or(feeds.len() % COLOURS.len())
}

/// Whether an event lasting from `start` to `end` is on day `d`.
pub(super) fn touches(start: i64, end: i64, d: Day) -> bool {
    let day = d.number() * DAY_MIN;
    start < day + DAY_MIN && end.max(start + 1) > day
}

/// Calendars and events as if fetched, for pictures.
#[cfg(test)]
pub fn pretend(names: &[&str], events: Vec<(usize, Event)>) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    s.loaded = true;
    s.feeds = names
        .iter()
        .enumerate()
        .map(|(i, n)| Feed {
            id: i as u64,
            name: (*n).into(),
            link: String::new(),
            colour: COLOURS[i],
            colour_index: i,
            count: Some(events.iter().filter(|(f, _)| *f == i).count()),
        })
        .collect();
    s.events = events.into_iter().map(|(i, e)| (i as u64, e)).collect();
}
