use super::*;

#[test]
fn chennai_dec_2026_sunrise_and_sunset_are_realistic() {
    let day = Day { year: 2026, month: 12, day: 22 };
    let (sr, ss) = sunrise_sunset(day, 13.08, 80.27, 330).unwrap();
    assert!((385..=395).contains(&sr), "unexpected sunrise min: {sr}");
    assert!((1065..=1075).contains(&ss), "unexpected sunset min: {ss}");
    assert!(sunrise_sunset(day, 80.0, 0.0, 0).is_none());
}

#[test]
fn vratam_counts_match_2026_lunar_cycles_in_ist() {
    let (mut total_ek, mut total_pr, mut total_sk) = (0, 0, 0);
    for m in 1..=12 {
        let (mut ek, mut pr, mut sk) = (0, 0, 0);
        for d in 1..=31 {
            let day = Day { year: 2026, month: m, day: d };
            if Day::from_number(day.number()) != day {
                continue;
            }
            for v in vratams_on_at(day, 13.08, 80.27, 330) {
                match v {
                    Vratam::Ekadashi => ek += 1,
                    Vratam::Pradosham => pr += 1,
                    Vratam::SankataharaChaturthi => sk += 1,
                }
            }
        }
        assert_eq!(ek, 2, "2026-{m:02} Ekadashi count");
        assert!((1..=3).contains(&pr), "2026-{m:02} Pradosham count: {pr}");
        assert!((1..=2).contains(&sk), "2026-{m:02} Sankatahara count: {sk}");
        total_ek += ek;
        total_pr += pr;
        total_sk += sk;
    }
    assert_eq!(total_ek, 24);
    assert!((24..=26).contains(&total_pr));
    assert!((12..=13).contains(&total_sk));
}

#[test]
fn resolve_coords_returns_finite_values() {
    let (lat, lon, off) = resolve_coords();
    assert!((-90.0..=90.0).contains(&lat));
    assert!((-180.0..=180.0).contains(&lon));
    assert!((-720..=840).contains(&off));
}
