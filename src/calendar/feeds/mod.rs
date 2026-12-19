//! Calendars followed by their secret link (Google Calendar, Outlook,
//! Todoist): read only, never written to. The links are kept sealed for this
//! Windows user in `data\calendars.json` (see `clipboard::secret`), and the
//! events fetched every half hour and kept in memory only.

mod store;
mod sync;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use super::dates::Day;
use super::ics::Event;
use crate::config::Rgba;
use crate::net;
use store::{COLOURS, drop_feed, free_colour, new_id, room_for, save, state, touches};
use sync::{fetch, wake};

#[cfg(test)]
pub use store::pretend;
pub use store::{Check, Feed, name_from_link, normal_link};
pub use sync::{set_notes, start};

/// Follows the calendar behind the link on the clipboard: checked first,
/// in the background (see `check`).
pub fn add(text: &str) {
    let Some(link) = normal_link(text) else {
        state().check = Check::NotALink;
        return;
    };
    {
        let mut s = state();
        if s.check == Check::Checking {
            // One at a time.
            return;
        }
        s.check = match room_for(&s.feeds, &link) {
            Ok(()) => Check::Checking,
            Err(why) => why,
        };
        if s.check != Check::Checking {
            return;
        }
    }
    net::spawn("calendar check", move || {
        let found = fetch(&link);
        let mut s = state();
        // Asked again: the list may have changed while it was read.
        s.check = match found.and_then(|f| room_for(&s.feeds, &link).map(|()| f)) {
            Ok((name, events)) => {
                let name = name.unwrap_or_else(|| name_from_link(&link));
                let colour_index = free_colour(&s.feeds);
                let count = events.len();
                let id = new_id();
                s.feeds.push(Feed { id, name: name.clone(), link, colour: COLOURS[colour_index], colour_index, count: Some(count) });
                s.events.extend(events.into_iter().map(|e| (id, e)));
                save(&s.feeds);
                Check::Found { name, events: count }
            }
            Err(why) => why,
        };
        drop(s);
        wake();
    });
}

/// Stops following calendar `i`; its link is forgotten.
pub fn remove(i: usize) {
    let mut s = state();
    if !drop_feed(&mut s, i) {
        return;
    }
    save(&s.feeds);
    s.check = Check::Idle;
    drop(s);
    // So the calendar shows it gone.
    wake();
}

pub fn feeds() -> Vec<Feed> {
    state().feeds.clone()
}

pub fn check() -> Check {
    state().check.clone()
}

/// The events on day `d`, in their calendar's colour: all-day ones first.
pub fn on(d: Day) -> Vec<(Rgba, Event)> {
    let s = state();
    let colour = |id: u64| s.feeds.iter().find(|f| f.id == id).map_or(COLOURS[0], |f| f.colour);
    let mut out: Vec<(Rgba, Event)> = s.events.iter().filter(|(_, e)| touches(e.start, e.end, d)).map(|(id, e)| (colour(*id), e.clone())).collect();
    out.sort_by_key(|(_, e)| (!e.all_day, e.start));
    out
}

/// The colours of the calendars with events on day `d`, once each.
pub fn colours_on(d: Day) -> Vec<Rgba> {
    let s = state();
    let seen: HashSet<u64> = s.events.iter().filter(|(_, e)| touches(e.start, e.end, d)).map(|(id, _)| *id).collect();
    s.feeds.iter().filter(|f| seen.contains(&f.id)).map(|f| f.colour).collect()
}
