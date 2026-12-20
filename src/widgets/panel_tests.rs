use windows::Foundation::Numerics::Vector2;

use super::drives::Drive;
use super::panel::{GAP, WidgetAction, WidgetsPanel, columns};
use super::sky::Sky;
use super::timer_card::{MINUTE_MIN_H, MINUTES, RING, TIMER_BUTTON, TIMER_HEAD, TIMER_MIN_W, arc, minute_columns, minute_rows, ring_size};
use super::weather::{DayAhead, Report};
use super::weather_card::{FRESH_MS, RETRY_MS, stale};
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::ui::hit::Action;

#[test]
fn every_drive_shown_has_a_card_that_opens_it() {
    for n in [1usize, 4, 8] {
        let mut w = WidgetsPanel::new();
        w.drives = (0..n).map(|i| Drive { letter: char::from(b'C' + i as u8), free: "812 GB".into(), value: 0.5 }).collect();
        let mut hits = Vec::new();
        crate::ui::painter::shot::take(&format!("drives-{n}"), 528, 202, |p| w.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 }, &mut hits));
        let opens: Vec<char> = hits.iter().filter_map(|h| if let Action::Widget(WidgetAction::OpenDrive(c)) = h.action { Some(c) } else { None }).collect();
        assert_eq!(opens, w.drives.iter().map(|d| d.letter).collect::<Vec<_>>());
    }
}

#[test]
fn the_widgets_share_the_tab_half_weather_a_third_drives_and_the_timer_the_rest() {
    // #55: weather ~50%, drives 30-35%, timers 15-20%.
    let area = RectF { x: 10.0, y: 0.0, w: 528.0, h: 200.0 };
    let (w, d, t) = columns(area);
    let share = |r: RectF| r.w / (area.w - 2.0 * GAP);
    assert!((share(w) - 0.50).abs() < 0.01, "weather {}", share(w));
    assert!((0.30..=0.35).contains(&share(d)), "drives {}", share(d));
    assert!((0.15..=0.20 + 0.001).contains(&share(t)), "timer {}", share(t));
    assert!((w.x - area.x).abs() < 0.01 && (d.x - (w.x + w.w + GAP)).abs() < 0.01 && (t.x - (d.x + d.w + GAP)).abs() < 0.01);
    assert!((t.x + t.w - (area.x + area.w)).abs() < 0.01, "fills the tab");
}

#[test]
fn the_timer_keeps_room_for_its_list_on_a_narrow_island() {
    let (_, _, t) = columns(RectF { x: 0.0, y: 0.0, w: 420.0, h: 200.0 });
    assert!(t.w >= TIMER_MIN_W);
}

#[test]
fn the_timer_minutes_are_a_compact_list_under_its_name() {
    let inner = RectF { x: 0.0, y: 0.0, w: 80.0, h: 180.0 };
    assert_eq!(minute_columns(inner), 1);
    let rows = minute_rows(inner);
    assert_eq!(rows.len(), MINUTES.len());
    assert!(rows.iter().all(|r| r.w == inner.w && r.y >= inner.y + TIMER_HEAD));
    assert!(rows.windows(2).all(|p| p[1].y > p[0].y + p[0].h - 0.01), "one under another");
    assert!(rows.last().map(|r| r.y + r.h <= inner.y + inner.h + 0.01).unwrap());
}

#[test]
fn a_short_island_gets_the_minutes_two_by_two_big_enough_to_click() {
    // The shortest open island (200 DIP) leaves the timer about 110 DIP.
    let inner = RectF { x: 0.0, y: 0.0, w: 70.0, h: 110.0 };
    assert_eq!(minute_columns(inner), 2);
    let rows = minute_rows(inner);
    assert_eq!(rows.len(), MINUTES.len());
    assert!(rows.iter().all(|r| r.h >= MINUTE_MIN_H && r.w > 0.0), "{rows:?}");
    assert!(rows.iter().all(|r| r.y + r.h <= inner.y + inner.h + 0.01 && r.x + r.w <= inner.x + inner.w + 0.01));
    // Nothing goes below zero however little room there is.
    let tiny = RectF { h: 20.0, ..inner };
    assert!(minute_rows(tiny).iter().all(|r| r.h >= 0.0));
    assert!(ring_size(tiny) >= 0.0);
}

#[test]
fn the_running_timer_ring_fits_its_narrower_tile() {
    let inner = RectF { x: 0.0, y: 0.0, w: 80.0, h: 180.0 };
    let ring = ring_size(inner);
    assert!(ring <= inner.w && ring <= RING);
    assert!(ring + TIMER_BUTTON + GAP <= inner.h, "room for its buttons");
}

#[test]
fn weather_is_asked_again_after_half_an_hour_or_sooner_after_a_failure() {
    assert!(stale(None, false, 0));
    assert!(!stale(Some(0), false, FRESH_MS - 1));
    assert!(stale(Some(0), false, FRESH_MS));
    assert!(!stale(Some(0), true, RETRY_MS - 1));
    assert!(stale(Some(0), true, RETRY_MS));
}

#[test]
fn weather_card_prefers_auto_location_unless_manual_place_is_active() {
    use super::weather_card::WeatherCard;
    use crate::config::{TempUnit, WidgetsCfg};
    let mut card = WeatherCard::default();
    assert_eq!(card.query_key(), "");
    card.follow(&WidgetsCfg { place: "London".into(), units: TempUnit::Auto, auto_location: false });
    assert_eq!(card.query_key(), "London");
    card.follow(&WidgetsCfg { place: "London".into(), units: TempUnit::Auto, auto_location: true });
    assert_eq!(card.query_key(), "");
}

#[test]
fn the_ring_starts_at_the_top_and_ends_where_its_part_ends() {
    let near = |p: Vector2, x: f32, y: f32| (p.x - x).abs() < 0.01 && (p.y - y).abs() < 0.01;
    let quarter = arc(0.0, 0.0, 10.0, 0.25);
    assert!(near(quarter[0], 0.0, -10.0) && near(*quarter.last().unwrap(), 10.0, 0.0));
    assert!(near(*arc(0.0, 0.0, 10.0, 1.0).last().unwrap(), 0.0, -10.0));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_widgets() {
    let day = |n: u8, sky, high, low| DayAhead { day: crate::calendar::dates::Day { year: 2026, month: 12, day: n }, sky, high, low };
    let days = vec![day(7, Sky::Partly, 9.0, 3.0), day(8, Sky::Clear, 11.0, 2.0), day(9, Sky::Rain, 8.0, 5.0), day(10, Sky::Cloudy, 7.0, 4.0), day(11, Sky::Snow, 1.0, -3.0)];
    let report = Report { place: "Lisbon".into(), country: "PT".into(), now: 8.0, feels: 6.0, sky: Sky::Partly, words: "Partly cloudy", is_day: true, days };
    let drive = |letter, free: &str, value| Drive { letter, free: free.into(), value };
    let mut w = WidgetsPanel::new();
    w.weather.report = Some(report);
    w.weather.place = "Lisbon".into();
    w.drives = vec![drive('C', "182 GB", 0.62), drive('D', "640 GB", 0.34)];
    crate::ui::painter::shot::tab(PanelId::Widgets, |p, area, hits| w.draw(p, area, hits));
}
