//! Reads a calendar file (iCalendar, RFC 5545) as served by Google Calendar,
//! Outlook or Todoist: its events between two times, repeating ones laid out
//! by `repeat`. Times come out in local minutes since 1970, as
//! reminders count them (see `remind::now`).

mod parse;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, TimeZone, Utc};

use super::zone::Named;
use parse::{raw_events, unescape};

/// The most times one repeating event is laid out.
const MOST_TIMES: usize = 1000;
/// The most events read from one file, and kept from it.
const MOST_EVENTS: usize = 20_000;
/// Years outside these are taken for "never" or a mistake, and left out.
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2200;
/// The longest an event is taken to last (minutes): a year.
const LONGEST: i64 = 366 * DAY_MIN;
const DAY_MIN: i64 = 24 * 60;
/// The title of an event that has none (a "busy" block).
const NAMELESS: &str = k!("Busy");
/// The longest a calendar's name is kept.
const NAME_MOST: usize = 40;

/// One event, or one time of a repeating one.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: Arc<str>,
    /// Local minutes since 1970.
    pub start: i64,
    pub end: i64,
    /// All day long: `start` is the day's midnight.
    pub all_day: bool,
}

/// The events of `text` that touch `from..to` (local minutes), first ones
/// first; `None` when it is no calendar at all (a web page, say).
/// `local` turns an instant into local time.
pub fn read(text: &str, from: i64, to: i64, local: &dyn Fn(DateTime<Utc>) -> NaiveDateTime) -> Option<Vec<Event>> {
    let lines = unfold(text);
    if !lines.iter().any(|l| l.trim_start_matches('\u{feff}').eq_ignore_ascii_case("BEGIN:VCALENDAR")) {
        return None;
    }
    let raws = raw_events(&lines);
    // Times of repeating events moved elsewhere, by event.
    let moved: HashSet<(String, i64)> =
        raws.iter().filter(|r| !r.uid.is_empty()).filter_map(|r| Some((r.uid.clone(), r.recurrence_id?.local(local)?))).collect();
    let mut out: Vec<Event> = raws
        .iter()
        .filter(|r| !r.cancelled)
        .flat_map(|r| r.times(from, to, local).into_iter().filter(|e| r.recurrence_id.is_some() || !moved.contains(&(r.uid.clone(), e.start))))
        .filter(|e| e.start < to && e.end.max(e.start + 1) > from)
        .take(MOST_EVENTS)
        .collect();
    out.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    Some(out)
}

/// The calendar's own name, when it gives one.
pub fn name(text: &str) -> Option<String> {
    let lines = unfold(text);
    let p = lines.iter().filter_map(|l| Prop::of(l)).find(|p| p.name == "X-WR-CALNAME")?;
    Some(unescape(&p.value)).map(|n| n.trim().chars().take(NAME_MOST).collect::<String>()).filter(|n| !n.is_empty())
}

/// The lines, long ones joined again (a line going on starts with a space).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (line.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => out.push(line.to_string()),
        }
    }
    out
}

/// One line: `NAME;PARAM=x:value`.
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn of(line: &str) -> Option<Prop> {
        // The value starts at the first colon outside quotes.
        let mut quoted = false;
        let (colon, _) = line.char_indices().find(|&(_, c)| {
            quoted ^= c == '"';
            c == ':' && !quoted
        })?;
        let mut head = line[..colon].split(';');
        let name = head.next()?.to_ascii_uppercase();
        let params = head
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
            .collect();
        Some(Prop { name, params, value: line[colon + 1..].to_string() })
    }

    fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Its value as times (EXDATE may hold several).
    fn times(&self) -> Vec<When> {
        self.value.split(',').filter_map(|v| When::of(v, self)).collect()
    }
}

/// Where a time is told: in UTC, in a named zone, or as written (local).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Utc,
    Named(Named),
    Local,
}

/// A time as the file gives it.
#[derive(Clone, Copy, Debug)]
struct When {
    at: NaiveDateTime,
    zone: Zone,
    /// A whole day rather than a time.
    date: bool,
}

impl When {
    fn of(value: &str, p: &Prop) -> Option<When> {
        let v = value.trim();
        if p.param("VALUE").is_some_and(|t| t.eq_ignore_ascii_case("DATE")) || v.len() == 8 {
            let day = NaiveDate::parse_from_str(v, "%Y%m%d").ok().filter(|d| YEARS.contains(&d.year()))?;
            return Some(When { at: day.and_hms_opt(0, 0, 0)?, zone: Zone::Local, date: true });
        }
        let (v, utc) = v.strip_suffix(['Z', 'z']).map_or((v, false), |v| (v, true));
        let at = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok().filter(|t| YEARS.contains(&t.year()))?;
        let zone = if utc { Zone::Utc } else { p.param("TZID").map_or(Zone::Local, zone_named) };
        Some(When { at, zone, date: false })
    }

    /// Local minutes since 1970.
    fn local(self, local: &dyn Fn(DateTime<Utc>) -> NaiveDateTime) -> Option<i64> {
        let t = match self.zone {
            Zone::Local => self.at,
            Zone::Utc => local(Utc.from_utc_datetime(&self.at)),
            Zone::Named(z) => local(z.utc(self.at)?),
        };
        Some(t.and_utc().timestamp().div_euclid(60))
    }

    /// What the clocks of `zone` show then. A time as written stays as it is,
    /// and one in UTC does for an event that is told as written.
    fn on_clocks_of(self, zone: Zone) -> Option<NaiveDateTime> {
        let utc = match self.zone {
            Zone::Local => return Some(self.at),
            z if z == zone => return Some(self.at),
            Zone::Utc => self.at,
            Zone::Named(z) => z.utc(self.at)?.naive_utc(),
        };
        match zone {
            Zone::Named(z) => z.clock(utc),
            Zone::Utc | Zone::Local => Some(utc),
        }
    }
}

/// A zone by its IANA name, or by Windows' (Outlook writes those); an
/// unknown one is taken as local.
fn zone_named(name: &str) -> Zone {
    // Some write a path before the name: "/mozilla.org/20050126_1/Europe/Berlin".
    let tails = std::iter::once(name).chain(name.match_indices('/').map(|(i, _)| &name[i + 1..]));
    tails.filter(|t| !t.is_empty()).find_map(Named::iana).or_else(|| Named::windows(name)).map_or(Zone::Local, Zone::Named)
}
