//! Curated global & region-aware special days (fixed and Nth-weekday observances).
//! Pure Rust, zero network required, zero emojis.

use super::dates::Day;

/// Returns whether `d` is the `n`th occurrence (1-based) of `weekday` (0=Mon..6=Sun) in its month.
fn is_nth_weekday(d: Day, weekday: u8, n: u8) -> bool {
    d.weekday() == weekday && ((d.day - 1) / 7) + 1 == n
}

/// Returns special observance names occurring on `d` for ISO country code `country` (e.g. `"IN"`, `"US"`).
pub fn special_days(d: Day, country: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    let cc = country.trim().to_ascii_uppercase();

    // Global fixed special days.
    match (d.month, d.day) {
        (1, 1) => out.push("New Year's Day"),
        (2, 14) => out.push("Valentine's Day"),
        (3, 8) => out.push("Women's Day"),
        (3, 20) => out.push("World Happiness Day"),
        (4, 22) => out.push("Earth Day"),
        (5, 1) => out.push("Labour Day"),
        (6, 5) => out.push("World Environment Day"),
        (6, 21) => out.push("International Yoga Day"),
        (9, 27) => out.push("World Tourism Day"),
        (10, 31) => out.push("Halloween"),
        (11, 19) => out.push("International Men's Day"),
        (12, 25) => out.push("Christmas Day"),
        (12, 31) => out.push("New Year's Eve"),
        _ => {}
    }

    // Global floating Sunday observances.
    if d.month == 5 && is_nth_weekday(d, 6, 2) {
        out.push("Mother's Day");
    } else if d.month == 6 && is_nth_weekday(d, 6, 3) {
        out.push("Father's Day");
    } else if d.month == 8 && is_nth_weekday(d, 6, 1) {
        out.push("Friendship Day");
    }

    // Regional special days.
    match cc.as_str() {
        "IN" => match (d.month, d.day) {
            (1, 12) => out.push("National Youth Day"),
            (1, 14) => out.push("Pongal / Makar Sankranti"),
            (1, 26) => out.push("Republic Day"),
            (2, 28) => out.push("National Science Day"),
            (8, 15) => out.push("Independence Day"),
            (8, 29) => out.push("National Sports Day"),
            (9, 5) => out.push("Teachers' Day"),
            (9, 15) => out.push("Engineers' Day"),
            (10, 2) => out.push("Gandhi Jayanti"),
            (11, 14) => out.push("Children's Day"),
            _ => {}
        },
        "US" => {
            if d.month == 7 && d.day == 4 {
                out.push("Independence Day");
            } else if d.month == 11 && d.day == 11 {
                out.push("Veterans Day");
            } else if d.month == 11 && is_nth_weekday(d, 3, 4) {
                out.push("Thanksgiving Day");
            }
        }
        "GB" => match (d.month, d.day) {
            (4, 23) => out.push("St George's Day"),
            (11, 5) => out.push("Guy Fawkes Night"),
            (12, 26) => out.push("Boxing Day"),
            _ => {}
        },
        _ => {}
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_valentines_mothers_day_and_regional_days() {
        assert_eq!(special_days(Day { year: 2026, month: 2, day: 14 }, "IN"), vec!["Valentine's Day"]);
        assert!(special_days(Day { year: 2026, month: 5, day: 10 }, "IN").contains(&"Mother's Day"));
        assert!(special_days(Day { year: 2026, month: 6, day: 21 }, "IN").contains(&"Father's Day"));
        assert!(special_days(Day { year: 2026, month: 6, day: 21 }, "IN").contains(&"International Yoga Day"));
        assert!(special_days(Day { year: 2026, month: 1, day: 26 }, "IN").contains(&"Republic Day"));
        assert!(special_days(Day { year: 2026, month: 7, day: 4 }, "US").contains(&"Independence Day"));
    }
}
