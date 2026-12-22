//! Location-aware Government Holidays via Google's public holiday ICS calendars,
//! cached locally in `data/holidays_<CC>.ics` with built-in national fallback for offline use.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SISO3166CTRYNAME};
use windows::core::PCWSTR;

use super::dates::Day;
use super::ics::{self, Event};
use super::words::DAY_MIN;
use crate::config::data_dir;
use crate::events::{AppEvent, EventSender};
use crate::net::{self, Net};
use crate::log;

const CACHE_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MAX_ICS_BYTES: u32 = 2 * 1024 * 1024;

#[derive(Default)]
struct HolidayState {
    country: String,
    by_day: HashMap<i64, Vec<String>>,
    fetching: bool,
}

static STATE: OnceLock<Mutex<HolidayState>> = OnceLock::new();

fn state() -> std::sync::MutexGuard<'static, HolidayState> {
    STATE.get_or_init(|| Mutex::new(HolidayState::default())).lock().unwrap_or_else(|e| e.into_inner())
}

/// Detects the user's ISO 3166-1 alpha-2 country code from config override or Windows region.
pub fn resolve_country(override_code: &str) -> String {
    let trimmed = override_code.trim().to_ascii_uppercase();
    if trimmed.len() == 2 && trimmed.chars().all(|c| c.is_ascii_alphabetic()) {
        return trimmed;
    }
    let mut buf = [0u16; 8];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SISO3166CTRYNAME, Some(&mut buf)) };
    if n > 1 {
        let s = String::from_utf16_lossy(&buf[..(n as usize - 1).min(buf.len())]).trim().to_ascii_uppercase();
        if s.len() == 2 {
            return s;
        }
    }
    "IN".into()
}

/// Maps ISO country code to Google's free public holiday ICS calendar slug.
pub fn google_holiday_slug(cc: &str) -> &'static str {
    match cc.to_ascii_uppercase().as_str() {
        "IN" => "en.indian",
        "US" => "en.usa",
        "GB" | "UK" => "en.uk",
        "CA" => "en.canadian",
        "AU" => "en.australian",
        "SG" => "en.singapore",
        "DE" => "en.german",
        "FR" => "en.french",
        "JP" => "en.japanese",
        "NZ" => "en.new_zealand",
        "AE" => "en.ae",
        "BR" => "en.brazilian",
        "ES" => "en.spain",
        "IT" => "en.italian",
        "MY" => "en.malaysia",
        "PH" => "en.philippines",
        "ZA" => "en.sa",
        "LK" => "en.lk",
        _ => "en.usa",
    }
}

fn cache_path(cc: &str) -> PathBuf {
    data_dir().join(format!("holidays_{}.ics", cc.to_ascii_lowercase()))
}

fn parse_ics_into_map(text: &str) -> HashMap<i64, Vec<String>> {
    let today = Day::today().number();
    let (from, to) = ((today - 400) * DAY_MIN, (today + 750) * DAY_MIN);
    let local = |t: chrono::DateTime<chrono::Utc>| t.with_timezone(&chrono::Local).naive_local();
    let events: Vec<Event> = ics::read(text, from, to, &local).unwrap_or_default();
    let mut map: HashMap<i64, Vec<String>> = HashMap::new();
    for e in events {
        let day_n = e.start.div_euclid(DAY_MIN);
        let list = map.entry(day_n).or_default();
        let title = e.title.trim().to_string();
        if !title.is_empty() && !list.iter().any(|x| x.eq_ignore_ascii_case(&title)) {
            list.push(title);
        }
    }
    map
}

/// Ensures holidays for `country` are loaded from local cache and refreshed online if stale.
pub fn ensure_loaded(override_code: &str, tx: &EventSender) {
    let cc = resolve_country(override_code);
    let path = cache_path(&cc);
    let mut needs_fetch = false;
    {
        let mut st = state();
        if st.country != cc {
            st.country = cc.clone();
            st.by_day = std::fs::read_to_string(&path).map(|t| parse_ics_into_map(&t)).unwrap_or_default();
        }
        let fresh = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < CACHE_TTL);
        if (!fresh || st.by_day.is_empty()) && !st.fetching {
            st.fetching = true;
            needs_fetch = true;
        }
    }
    if !needs_fetch {
        return;
    }
    let tx = tx.clone();
    let slug = google_holiday_slug(&cc);
    let url = format!("https://calendar.google.com/calendar/ical/{slug}%23holiday%40group.v.calendar.google.com/public/basic.ics");
    net::spawn("gov-holidays", move || {
        let fetched = Net::new()
            .ok()
            .and_then(|n| n.bytes_up_to(&url, MAX_ICS_BYTES).ok().flatten());
        if let Some(bytes) = fetched {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let parsed = parse_ics_into_map(&text);
            if !parsed.is_empty() {
                let _ = std::fs::write(&path, &text);
                let mut st = state();
                if st.country == cc {
                    st.by_day = parsed;
                }
                tx.send(AppEvent::CalendarsChanged);
            }
        } else {
            log::debug(&format!("holiday feed unavailable for {cc}"));
        }
        state().fetching = false;
    });
}

/// Returns government holiday names for `d` (from cached Google ICS or fallback core holidays).
pub fn on(d: Day) -> Vec<String> {
    let st = state();
    if let Some(list) = st.by_day.get(&d.number()) && !list.is_empty() {
        return list.clone();
    }
    let cc = if st.country.is_empty() { "IN" } else { st.country.as_str() };
    fallback_national(d, cc).into_iter().map(String::from).collect()
}

/// Minimal fixed-date national holiday fallback shown only before the first online ICS fetch.
fn fallback_national(d: Day, cc: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    match (cc, d.month, d.day) {
        ("IN", 1, 26) => out.push("Republic Day"),
        ("IN", 8, 15) => out.push("Independence Day"),
        ("IN", 10, 2) => out.push("Gandhi Jayanti"),
        ("IN", 12, 25) => out.push("Christmas Day"),
        ("US", 1, 1) => out.push("New Year's Day"),
        ("US", 7, 4) => out.push("Independence Day"),
        ("US", 11, 11) => out.push("Veterans Day"),
        ("US", 12, 25) => out.push("Christmas Day"),
        ("GB" | "UK", 1, 1) => out.push("New Year's Day"),
        ("GB" | "UK", 12, 25) => out.push("Christmas Day"),
        ("GB" | "UK", 12, 26) => out.push("Boxing Day"),
        (_, 1, 1) => out.push("New Year's Day"),
        (_, 12, 25) => out.push("Christmas Day"),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_countries_and_parses_google_holiday_ics() {
        assert_eq!(google_holiday_slug("in"), "en.indian");
        assert_eq!(google_holiday_slug("US"), "en.usa");
        assert_eq!(resolve_country("sg"), "SG");
        assert_eq!(fallback_national(Day { year: 2026, month: 1, day: 26 }, "IN"), vec!["Republic Day"]);
        let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261225\r\nDTEND;VALUE=DATE:20261226\r\nSUMMARY:Christmas Day\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let m = parse_ics_into_map(ics);
        let d = Day { year: 2026, month: 12, day: 25 };
        assert!(m.get(&d.number()).is_some_and(|v| v.contains(&"Christmas Day".into())));
    }
}
