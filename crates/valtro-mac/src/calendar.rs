//! macOS Calendar month grid and New Year countdown helpers.

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthGrid {
    pub title: String,
    pub year: i32,
    pub month: u32,
    /// Leading empty cells (`0..6`, Sunday-first) followed by day numbers `1..=days`.
    pub cells: Vec<Option<u32>>,
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    let next = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap_or(NaiveDate::MIN);
    let cur = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(NaiveDate::MIN);
    (next - cur).num_days().max(28) as u32
}

pub fn build_month(year: i32, month: u32) -> MonthGrid {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_else(|| Local::now().date_naive());
    let lead = first.weekday().num_days_from_sunday() as usize;
    let days = days_in_month(year, month);
    let mut cells = vec![None; lead];
    for d in 1..=days {
        cells.push(Some(d));
    }
    MonthGrid {
        title: first.format("%B %Y").to_string(),
        year,
        month,
        cells,
    }
}

/// Returns `(next_year, "DDd HH:MM:SS")` until midnight Jan 1.
pub fn new_year_countdown(now: NaiveDateTime) -> (i32, String) {
    let target_year = now.year() + 1;
    let jan1 = NaiveDate::from_ymd_opt(target_year, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
    let secs = (jan1 - now).num_seconds().max(0);
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    let s = secs % 60;
    (target_year, format!("{d:02}d {h:02}:{m:02}:{s:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_grid_and_countdown_compute_accurately() {
        let g = build_month(2026, 12);
        assert_eq!(g.cells.iter().flatten().count(), 31);
        let dt = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let (yr, label) = new_year_countdown(dt);
        assert_eq!(yr, 2027);
        assert_eq!(label, "01d 12:00:00");
    }
}
