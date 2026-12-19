use super::*;
use chrono::NaiveDate;

#[test]
fn unknown_zones_are_no_zones() {
    for name in ["", "Nowhere", "York", "Standard Time", "Europe/Nowhere"] {
        assert_eq!(Named::iana(name), None, "{name}");
    }
    assert_eq!(Named::windows("Nowhere Standard Time"), None);
    assert_eq!(Named::iana("Asia/Kolkata"), Named::iana("Asia/Kolkata"));
}

/// The hours clocks change at, every night of a year, against the table of another library.
#[test]
fn windows_zones_agree_with_the_iana_table() {
    let names = [
        "America/New_York",
        "Europe/Berlin",
        "Asia/Kolkata",
        "Australia/Sydney",
        "America/Sao_Paulo",
        "Asia/Tokyo",
        "Europe/London",
        "Pacific/Auckland",
        "America/Los_Angeles",
        "Asia/Kathmandu",
    ];
    let first = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(0, 30, 0).unwrap();
    for name in names {
        let (ours, theirs) = (Named::iana(name).unwrap(), name.parse::<chrono_tz::Tz>().unwrap());
        for (night, h) in (0..365).flat_map(|n| (0..5).map(move |h| (n, h))) {
            let at = first + Duration::days(night) + Duration::hours(h);
            assert_eq!(
                ours.clock(at).unwrap(),
                Utc.from_utc_datetime(&at).with_timezone(&theirs).naive_local(),
                "{name} {at}"
            );
            let want = theirs
                .from_local_datetime(&at)
                .earliest()
                .or_else(|| theirs.from_local_datetime(&(at + Duration::hours(1))).earliest())
                .unwrap();
            assert_eq!(ours.utc(at).unwrap(), want, "{name} {at}");
        }
    }
}
