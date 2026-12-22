//! Real astronomical New Moon (Amavasai) and Full Moon (Pournami) dates using
//! Meeus's lunar phase algorithm (Astronomical Algorithms, Ch. 49), converted
//! to the PC's local timezone so dates match regional panchangam calendars.

use chrono::{Local, TimeZone, Utc};

use super::dates::Day;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoonPhase {
    Amavasai,
    Pournami,
}

impl MoonPhase {
    pub fn label(self) -> &'static str {
        match self {
            MoonPhase::Amavasai => "Amavasai (New Moon)",
            MoonPhase::Pournami => "Pournami (Full Moon)",
        }
    }
}

/// Converts a lunation index `k` (integer = New Moon, `.5` = Full Moon) to Unix ms (UTC).
fn phase_unix_ms(k: f64) -> i64 {
    let t = k / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let t4 = t3 * t;

    let mut jde = 2451550.09766
        + 29.530588861 * k
        + 0.00015437 * t2
        - 0.000000150 * t3
        + 0.00000000073 * t4;

    let deg = std::f64::consts::PI / 180.0;
    let e = 1.0 - 0.002516 * t - 0.0000074 * t2;
    let m = (2.5534 + 29.10535670 * k - 0.0000014 * t2 - 0.00000011 * t3) * deg;
    let mp = (201.5643 + 385.81693528 * k + 0.0107582 * t2 + 0.00001238 * t3 - 0.000000058 * t4) * deg;
    let f = (160.7108 + 390.67050284 * k - 0.0016118 * t2 - 0.00000227 * t3 + 0.000000011 * t4) * deg;
    let o = (124.7746 - 1.56375588 * k + 0.0020672 * t2 + 0.00000215 * t3) * deg;

    let frac = (k - k.floor()).abs();
    if frac < 0.25 || frac > 0.75 {
        // New Moon (Amavasai) correction terms.
        jde += -0.40720 * mp.sin()
            + 0.17241 * e * m.sin()
            + 0.01608 * (2.0 * mp).sin()
            + 0.01039 * (2.0 * f).sin()
            + 0.00739 * e * (mp - m).sin()
            - 0.00514 * e * (mp + m).sin()
            + 0.00208 * e * e * (2.0 * m).sin()
            - 0.00111 * (mp - 2.0 * f).sin()
            - 0.00057 * (mp + 2.0 * f).sin()
            + 0.00056 * e * (2.0 * mp + m).sin()
            - 0.00042 * (3.0 * mp).sin()
            + 0.00042 * e * (m + 2.0 * f).sin()
            + 0.00038 * e * (m - 2.0 * f).sin()
            - 0.00024 * e * (2.0 * mp - m).sin()
            - 0.00017 * o.sin();
    } else {
        // Full Moon (Pournami) correction terms.
        jde += -0.40614 * mp.sin()
            + 0.17302 * e * m.sin()
            + 0.01614 * (2.0 * mp).sin()
            + 0.01043 * (2.0 * f).sin()
            + 0.00734 * e * (mp - m).sin()
            - 0.00515 * e * (mp + m).sin()
            + 0.00209 * e * e * (2.0 * m).sin()
            - 0.00111 * (mp - 2.0 * f).sin()
            - 0.00057 * (mp + 2.0 * f).sin()
            + 0.00056 * e * (2.0 * mp + m).sin()
            - 0.00042 * (3.0 * mp).sin()
            + 0.00042 * e * (m + 2.0 * f).sin()
            + 0.00038 * e * (m - 2.0 * f).sin()
            - 0.00024 * e * (2.0 * mp - m).sin()
            - 0.00017 * o.sin();
    }

    // Approximate TT->UTC offset (~69s in 2020s); convert JDE to Unix milliseconds.
    ((jde - 2440587.5) * 86_400_000.0 - 69_000.0).round() as i64
}

fn day_from_unix_ms(ms: i64, offset_min: Option<i32>) -> Option<Day> {
    let utc = Utc.timestamp_millis_opt(ms).single()?;
    match offset_min {
        Some(min) => {
            let shifted = utc + chrono::Duration::minutes(i64::from(min));
            Some(Day { year: shifted.format("%Y").to_string().parse().ok()?, month: shifted.format("%m").to_string().parse().ok()?, day: shifted.format("%d").to_string().parse().ok()? })
        }
        None => {
            let loc = utc.with_timezone(&Local);
            Some(Day { year: loc.format("%Y").to_string().parse().ok()?, month: loc.format("%m").to_string().parse().ok()?, day: loc.format("%d").to_string().parse().ok()? })
        }
    }
}

/// Returns Amavasai or Pournami for `day` using the specified UTC offset (or PC local timezone if `None`).
pub fn phase_on_with_offset(day: Day, offset_min: Option<i32>) -> Option<MoonPhase> {
    let approx_year = f64::from(day.year) + (f64::from(day.month) - 0.5) / 12.0;
    let k0 = ((approx_year - 2000.0) * 12.3685).floor() as i64;
    for dk in -2..=2 {
        let base = (k0 + dk) as f64;
        for (k, phase) in [(base, MoonPhase::Amavasai), (base + 0.5, MoonPhase::Pournami)] {
            if day_from_unix_ms(phase_unix_ms(k), offset_min) == Some(day) {
                return Some(phase);
            }
        }
    }
    None
}

/// Returns Amavasai (New Moon) or Pournami (Full Moon) on `day` in the PC's local timezone.
pub fn phase_on(day: Day) -> Option<MoonPhase> {
    phase_on_with_offset(day, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dec_2026_matches_real_new_and_full_moon_dates_in_ist() {
        // December 2026 UTC: New Moon ~Dec 9 00:52 UTC (Dec 9 IST), Full Moon ~Dec 24 01:28 UTC (Dec 24 IST).
        assert_eq!(phase_on_with_offset(Day { year: 2026, month: 12, day: 9 }, Some(330)), Some(MoonPhase::Amavasai));
        assert_eq!(phase_on_with_offset(Day { year: 2026, month: 12, day: 24 }, Some(330)), Some(MoonPhase::Pournami));
        assert_eq!(phase_on_with_offset(Day { year: 2026, month: 12, day: 22 }, Some(330)), None);
    }

    #[test]
    fn every_month_in_2026_has_moon_phases() {
        let mut amavasai = 0;
        let mut pournami = 0;
        for m in 1..=12 {
            for d in 1..=31 {
                let day = Day { year: 2026, month: m, day: d };
                if Day::from_number(day.number()) != day {
                    continue;
                }
                match phase_on_with_offset(day, Some(330)) {
                    Some(MoonPhase::Amavasai) => amavasai += 1,
                    Some(MoonPhase::Pournami) => pournami += 1,
                    None => {}
                }
            }
        }
        assert!((12..=13).contains(&amavasai));
        assert!((12..=13).contains(&pournami));
    }
}
