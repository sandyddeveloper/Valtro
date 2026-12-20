//! The bar clock: its text and when to redraw it next.

use std::sync::atomic::{AtomicU8, Ordering};

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{DATE_LONGDATE, DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS, TIME_NOTIMEMARKER};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{PCWSTR, w};

use crate::config::TimeFormat;

const MINUTE_MS: u32 = 60_000;
static TIME_FORMAT: AtomicU8 = AtomicU8::new(0);

/// Sets the active 12h / 24h / system time display format globally for live clocks.
pub fn set_time_format(fmt: TimeFormat) {
    TIME_FORMAT.store(fmt as u8, Ordering::Relaxed);
}

/// Returns the currently active `TimeFormat`.
pub fn current_time_format() -> TimeFormat {
    TimeFormat::from_u8(TIME_FORMAT.load(Ordering::Relaxed))
}

/// Milliseconds from `sec:ms` past the minute to the next minute (1..=60000).
pub fn ms_to_next_minute(sec: u16, ms: u16) -> u32 {
    let into = u32::from(sec.min(59)) * 1_000 + u32::from(ms.min(999));
    MINUTE_MS - into
}

/// Milliseconds until the clock next changes.
pub fn delay_now() -> u32 {
    let t = unsafe { GetLocalTime() };
    ms_to_next_minute(t.wSecond, t.wMilliseconds)
}

/// (time, date) in the chosen format, e.g. ("8:45 PM", "12/6/2026") or ("20:45", "12/6/2026").
pub fn clock_text() -> (String, String) {
    let now = unsafe { GetLocalTime() };
    (format_local(now, true), date_text())
}

/// The narrow bar's clock: hides the AM/PM marker so vertical docks fit cleanly.
pub fn clock_text_short() -> (String, String) {
    let now = unsafe { GetLocalTime() };
    (format_local(now, false), strip_year(&date_text(), now.wYear))
}

/// A time of day (minutes from midnight) in the chosen format.
pub fn time_of(minute: u16) -> String {
    let t = SYSTEMTIME { wHour: minute / 60 % 24, wMinute: minute % 60, ..Default::default() };
    format_local(t, true)
}

/// Formats `t` using the active `TimeFormat` setting.
pub fn format_local(t: SYSTEMTIME, show_marker: bool) -> String {
    format_time_with(t, current_time_format(), show_marker)
}

/// Pure time formatter supporting explicit 12-hour, 24-hour, or Windows default locale.
pub fn format_time_with(t: SYSTEMTIME, fmt: TimeFormat, show_marker: bool) -> String {
    let (flags, pic) = match fmt {
        TimeFormat::H24 => (TIME_NOSECONDS, w!("HH:mm")),
        TimeFormat::H12 => (TIME_NOSECONDS, if show_marker { w!("h:mm tt") } else { w!("h:mm") }),
        TimeFormat::System => (if show_marker { TIME_NOSECONDS } else { TIME_NOSECONDS | TIME_NOTIMEMARKER }, PCWSTR::null()),
    };
    let mut buf = [0u16; 64];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), flags, Some(&t), pic, Some(&mut buf)) };
    wide_to_string(&buf, n)
}

fn date_text() -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, None, PCWSTR::null(), Some(&mut buf), PCWSTR::null()) };
    wide_to_string(&buf, n)
}

/// Today in short, with its weekday ("Mon 7 Dec").
pub fn day_text() -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), None, w!("ddd d MMM"), Some(&mut buf), PCWSTR::null()) };
    wide_to_string(&buf, n)
}

/// Today in the user's long format ("Monday, December 7, 2026"), for the
/// clock's tip.
pub fn long_date() -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), DATE_LONGDATE, None, PCWSTR::null(), Some(&mut buf), PCWSTR::null()) };
    wide_to_string(&buf, n)
}

/// A short date without its year (four digits, or two), wherever the
/// user's format puts it, and without the separator next to it.
pub fn strip_year(date: &str, year: u16) -> String {
    let not_part = |c: char| !c.is_alphanumeric();
    for y in [year.to_string(), format!("{:02}", year % 100)] {
        if let Some(rest) = date.strip_suffix(y.as_str()) {
            return rest.trim_end_matches(not_part).to_string();
        }
        if let Some(rest) = date.strip_prefix(y.as_str()) {
            return rest.trim_start_matches(not_part).to_string();
        }
    }
    date.to_string()
}

/// The text GetTimeFormatEx/GetDateFormatEx wrote (`n` counts the trailing nul).
fn wide_to_string(buf: &[u16], n: i32) -> String {
    let len = usize::try_from(n).unwrap_or(0).saturating_sub(1).min(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_minute_delay_counts_to_the_top_of_the_minute() {
        assert_eq!(ms_to_next_minute(15, 250), 44_750);
        assert_eq!(ms_to_next_minute(59, 999), 1);
        assert_eq!(ms_to_next_minute(0, 0), 60_000);
    }

    #[test]
    fn short_date_drops_the_year_in_any_order() {
        assert_eq!(strip_year("12/6/2026", 2026), "12/6");
        assert_eq!(strip_year("06-12-2026", 2026), "06-12");
        assert_eq!(strip_year("2026-12-06", 2026), "12-06");
        assert_eq!(strip_year("6.12.26", 2026), "6.12");
    }

    #[test]
    fn explicit_12h_and_24h_time_formats_render_correctly() {
        let pm = SYSTEMTIME { wHour: 13, wMinute: 35, ..Default::default() };
        let midnight = SYSTEMTIME { wHour: 0, wMinute: 5, ..Default::default() };
        assert_eq!(format_time_with(pm, TimeFormat::H24, true), "13:35");
        assert_eq!(format_time_with(midnight, TimeFormat::H24, true), "00:05");
        let h12_short = format_time_with(pm, TimeFormat::H12, false);
        assert_eq!(h12_short, "1:35");
        let h12_full = format_time_with(pm, TimeFormat::H12, true);
        assert!(h12_full.starts_with("1:35") && h12_full.len() > h12_short.len(), "{h12_full:?}");
        assert_eq!(format_time_with(midnight, TimeFormat::H12, false), "12:05");
    }
}
