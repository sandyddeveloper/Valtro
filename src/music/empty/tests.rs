//! Unit tests for the empty Music tab's launch targets and layout.

use super::render::{PILL_H, PILL_ICON, PILL_PAD, draw_pills};
use super::*;
use crate::layout::RectF;
use crate::ui::brand::Brands;
use crate::ui::hit::Action;

#[test]
fn one_installed_app_then_websites() {
    let names = |there: fn(&str) -> bool, player: &str| choose(there, player, &[]).into_iter().map(|p| p.0).collect::<Vec<_>>();
    assert_eq!(names(|_| true, ""), ["Spotify", "YouTube Music", "YouTube"]);
    assert_eq!(names(|t| t.contains("Zune"), ""), ["Media Player", "YouTube Music", "YouTube"]);
    assert_eq!(names(|_| false, ""), ["Spotify", "YouTube Music", "YouTube"]);
}

#[test]
fn the_followed_player_takes_the_app_slot() {
    let names = |there: fn(&str) -> bool, player: &str| choose(there, player, &[]).into_iter().map(|p| p.0).collect::<Vec<_>>();
    let zune = "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic";
    assert_eq!(names(|_| true, zune), ["Media Player", "YouTube Music", "YouTube"]);
    // One that Windows doesn't know is left out; the usual app takes its place.
    assert_eq!(names(|t| t.contains("Zune"), "Gone.App!X"), ["Media Player", "YouTube Music", "YouTube"]);
}

#[test]
fn a_player_named_by_its_exe_is_found_through_its_pin() {
    let exe = r"C:\Apps\ytm-rs\ytm-rs.exe".to_string();
    let pin = [exe.clone()];
    // No Applications folder entry for it, but the pin opens it.
    let names: Vec<String> = choose(|t| t == exe, "ytm-rs.exe", &pin).into_iter().map(|p| p.0).collect();
    assert_eq!(names, ["Ytm-rs", "YouTube Music", "YouTube"]);
    // Without that pin, Spotify Web is offered instead.
    let first = choose(|t| t == exe, "ytm-rs.exe", &[]).into_iter().next().map(|p| p.0);
    assert_eq!(first.as_deref(), Some("Spotify"));
}

#[test]
fn says_what_played_last() {
    let last = |title: &str, artist: &str| Last { title: title.into(), artist: artist.into(), art: None };
    assert_eq!(Last::second_line(Some(&last("Song", "Band"))), "Last: Song · Band");
    assert_eq!(Last::second_line(Some(&last("Video", ""))), "Last: Video");
    assert_eq!(Last::second_line(None), "Whatever you start shows up here");
}

#[test]
fn a_button_without_a_name_is_only_its_icon() {
    let places = vec![
        Place { name: Some("YouTube Music".into()), target: YOUTUBE_MUSIC.into(), icon: None },
        Place { name: None, target: YOUTUBE.into(), icon: None },
    ];
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("music-pills", 528, PILL_H as u32, |p| {
        draw_pills(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: PILL_H }, &places, &mut Brands::default(), &mut hits)
    });
    assert_eq!(hits[1].rect.w, PILL_PAD * 2.0 + PILL_ICON);
    assert!(hits[0].rect.w > hits[1].rect.w);
}

#[test]
fn every_place_can_be_clicked() {
    let places: Vec<Place> = choose(|_| true, "", &[]).into_iter().map(|(name, target)| Place { name: Some(name), target, icon: None }).collect();
    let mut hits = Vec::new();
    crate::ui::painter::shot::take("music-empty", 528, 202, |p| draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 }, None, &places, &mut Brands::default(), &mut hits));
    assert_eq!(hits.iter().map(|h| h.action.clone()).collect::<Vec<_>>(), [Action::Listen(0), Action::Listen(1), Action::Listen(2)]);
}
