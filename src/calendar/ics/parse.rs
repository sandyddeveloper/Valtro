//! VEVENT parsing, RRULE expansion, and RFC 5545 duration/text unescaping.

use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};

use super::super::repeat::Rule;
use super::{DAY_MIN, Event, LONGEST, MOST_EVENTS, MOST_TIMES, NAMELESS, Prop, When, Zone};

/// An event as written in the file.
pub(super) struct Raw {
    pub(super) uid: String,
    title: Arc<str>,
    start: When,
    end: Option<When>,
    /// Minutes, from DURATION.
    duration: Option<i64>,
    rule: Option<String>,
    skipped: Vec<When>,
    /// Which planned time of a repeating event this one replaces.
    pub(super) recurrence_id: Option<When>,
    pub(super) cancelled: bool,
}

/// The events of the file, alarms and time zones left out.
pub(super) fn raw_events(lines: &[String]) -> Vec<Raw> {
    let mut out = Vec::new();
    let mut props: Option<Vec<Prop>> = None;
    let mut inner = 0;
    for line in lines {
        let upper = line.to_ascii_uppercase();
        match (upper.as_str(), &mut props) {
            ("BEGIN:VEVENT", _) => (props, inner) = (Some(Vec::new()), 0),
            ("END:VEVENT", Some(_)) => {
                out.extend(props.take().and_then(Raw::of));
                if out.len() >= MOST_EVENTS {
                    break;
                }
            }
            (l, Some(_)) if l.starts_with("BEGIN:") => inner += 1,
            (l, Some(_)) if l.starts_with("END:") => inner -= 1,
            (_, Some(list)) if inner == 0 => list.extend(Prop::of(line)),
            _ => {}
        }
    }
    out
}

impl Raw {
    fn of(props: Vec<Prop>) -> Option<Raw> {
        let find = |name: &str| props.iter().find(|p| p.name == name);
        let first = |name: &str| find(name).and_then(|p| p.times().into_iter().next());
        Some(Raw {
            uid: find("UID").map(|p| p.value.clone()).unwrap_or_default(),
            title: find("SUMMARY")
                .map(|p| unescape(&p.value))
                .filter(|t| !t.trim().is_empty())
                .map(Arc::from)
                .unwrap_or_else(|| crate::i18n::tr(NAMELESS).into()),
            start: first("DTSTART")?,
            end: first("DTEND"),
            duration: find("DURATION").and_then(|p| duration(&p.value)),
            rule: find("RRULE").map(|p| p.value.clone()),
            skipped: props.iter().filter(|p| p.name == "EXDATE").flat_map(Prop::times).collect(),
            recurrence_id: first("RECURRENCE-ID"),
            cancelled: find("STATUS").is_some_and(|p| p.value.trim().eq_ignore_ascii_case("CANCELLED")),
        })
    }

    /// How long each time lasts (minutes).
    fn length(&self, local: &dyn Fn(DateTime<chrono::Utc>) -> NaiveDateTime) -> i64 {
        let measured = self.end.and_then(|e| Some(e.local(local)? - self.start.local(local)?)).filter(|m| *m > 0);
        measured.or(self.duration).unwrap_or(if self.start.date { DAY_MIN } else { 0 }).min(LONGEST)
    }

    /// Its times that may touch `from..to`.
    pub(super) fn times(&self, from: i64, to: i64, local: &dyn Fn(DateTime<Utc>) -> NaiveDateTime) -> Vec<Event> {
        let length = self.length(local);
        let event = |w: When| {
            let start = w.local(local)?;
            Some(Event { title: self.title.clone(), start, end: start.saturating_add(length), all_day: w.date })
        };
        let starts = self
            .rule
            .as_deref()
            .filter(|_| self.recurrence_id.is_none())
            .and_then(|r| self.repeats(r, from - length, to));
        match starts {
            Some(list) => list.into_iter().filter_map(event).collect(),
            // Once (or a rule `repeat` can't follow).
            None => event(self.start).into_iter().collect(),
        }
    }

    /// The times a repeating event starts between `from` and `to`.
    fn repeats(&self, rule: &str, from: i64, to: i64) -> Option<Vec<When>> {
        let rule = Rule::of(rule)?;
        let zone = self.start.zone;
        let skipped: HashSet<NaiveDateTime> = self.skipped.iter().filter_map(|s| s.on_clocks_of(zone)).collect();
        let in_utc = |at: NaiveDateTime| match zone {
            Zone::Named(z) => z.utc(at).map(|t| t.naive_utc()),
            Zone::Utc | Zone::Local => Some(at),
        };
        // Wide of the window: local time is at most a day from UTC.
        let edge = |m: i64| Some(Utc.timestamp_opt(m * 60, 0).single()?.naive_utc());
        let times = rule.times(self.start.at, edge(from - DAY_MIN)?, edge(to + DAY_MIN)?, MOST_TIMES, &in_utc);
        Some(times.into_iter().filter(|at| !skipped.contains(at)).map(|at| When { at, zone, date: self.start.date }).collect())
    }
}

/// Minutes in a DURATION such as `PT1H30M` or `P1D`; `None` for one that
/// isn't, or is too long to count.
fn duration(v: &str) -> Option<i64> {
    let v = v.trim().strip_prefix('+').unwrap_or(v.trim()).strip_prefix('P')?;
    let (mut total, mut n, mut time) = (0i64, 0i64, false);
    for c in v.chars() {
        let unit = match c {
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(i64::from(c as u8 - b'0'))?;
                continue;
            }
            'T' => {
                time = true;
                continue;
            }
            'W' => 7 * DAY_MIN,
            'D' => DAY_MIN,
            'H' => 60,
            'M' if time => 1,
            'S' => 0,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
        n = 0;
    }
    Some(total)
}

/// Text with its `\,`, `\;`, `\\` and line breaks undone (on one line).
pub(super) fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            },
            (c, false) => out.push(c),
        }
    }
    out
}
