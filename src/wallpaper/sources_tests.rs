//! Unit tests for wallpaper feed parsing, URLs, and file naming.

use super::*;
use serde_json::json;

const HD: (u32, u32) = (1920, 1080);

#[test]
fn bings_list_is_read_and_what_cannot_be_used_skipped() {
    let got = parse_bing(&json!({ "images": [
        { "urlbase": "/th?id=OHR.OldTown_EN-US123", "title": " An old town " },
        { "urlbase": "/th?id=OHR.../../evil", "title": "x" },
        { "urlbase": "https://elsewhere/OHR.A_1" },
        { "title": "no address" },
    ]}));
    assert_eq!(got, [Picture { id: "OHR.OldTown_EN-US123".into(), title: "An old town".into(), ..Picture::default() }]);
    assert!(parse_bing(&json!({})).is_empty());
}

#[test]
fn wallhaven_gives_only_safe_pictures_it_can_show() {
    let (got, pages) = parse_wallhaven(&json!({ "meta": { "last_page": 12 }, "data": [
        { "id": "ly9qzq", "file_type": "image/jpeg", "purity": "sfw" },
        { "id": "9mjoy1", "file_type": "image/png", "purity": "sfw" },
        { "id": "aaaaaa", "file_type": "image/png", "purity": "sketchy" },
        { "id": "../../x", "file_type": "image/png", "purity": "sfw" },
        { "id": "bbbbbb", "file_type": "video/mp4", "purity": "sfw" },
    ]}));
    assert_eq!(got.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["wh-ly9qzq-jpg", "wh-9mjoy1-png"]);
    assert_eq!(pages, 12);
    assert_eq!(parse_wallhaven(&json!({})), (vec![], 1));
}

#[test]
fn photos_are_the_wide_ones_with_their_maker() {
    let got = parse_picsum(&json!([
        { "id": "1015", "author": "Someone", "width": 6000, "height": 4000 },
        { "id": "7", "author": "Other", "width": 3000, "height": 4000 },
        { "id": "x/..", "author": "Other", "width": 6000, "height": 4000 },
    ]));
    assert_eq!(got, [Picture { id: "ps-1015".into(), title: "Photo by Someone".into(), ..Picture::default() }]);
}

#[test]
fn every_day_has_another_page_until_all_were_shown() {
    let pages: Vec<i64> = (0..12).map(|d| page_of(20_000 + d, 12).0).collect();
    assert!((1..=12).all(|p| pages.contains(&p)));
    assert_eq!(page_of(20_012, 12).0, page_of(20_000, 12).0);
    assert_eq!(page_of(20_012, 12).1, page_of(20_000, 12).1 + 1);
    assert_eq!(page_of(5, 1).0, 1);
}

#[test]
fn searches_ask_for_safe_pictures_as_large_as_the_screen() {
    for (s, ..) in SECTIONS {
        let Some((kind, q)) = s.search() else { continue };
        let url = wallhaven_search(kind, q, 3, HD);
        assert!(url.contains("purity=100&") && url.contains("atleast=1920x1080") && url.contains("ratios=16x9") && !url.contains(' '), "{url}");
    }
    assert_eq!((ratio((3440, 1440)), ratio((1080, 1920)), ratio((1920, 1200))), ("21x9", "9x16", "16x9"));
    assert!(wallhaven_search("100", "a", 1, (7680, 4320)).contains("atleast=3840x2160"));
}

#[test]
fn addresses_stay_on_the_services_own_hosts() {
    assert_eq!(address("wh-ly9qzq-png", HD, false).unwrap(), "https://w.wallhaven.cc/full/ly/wallhaven-ly9qzq.png");
    assert_eq!(address("wh-ly9qzq-png", HD, true).unwrap(), "https://th.wallhaven.cc/lg/ly/ly9qzq.jpg");
    assert_eq!(address("ps-1015", HD, false).unwrap(), "https://picsum.photos/id/1015/1920/1080.jpg");
    assert!(address("OHR.A_1", HD, true).unwrap().starts_with("https://www.bing.com/th?id=OHR.A_1_UHD.jpg&w=320&h=180"));
    for bad in ["wh-ly", "x-1", "OHR.a/../b", "OHR.a&url=evil"] {
        assert_eq!(address(bad, HD, false), None, "{bad}");
    }
}

#[test]
fn a_file_name_leads_back_to_its_picture() {
    for id in ["OHR.OldTown_EN-US123", "wh-ly9qzq-jpg", "ps-1015"] {
        assert_eq!(id_of_file(&file_name(id, HD)), Some(id));
    }
    assert_eq!((id_of_file("yours-0.jpg"), id_of_file("holiday.png")), (None, None));
}

#[test]
fn only_pictures_are_kept() {
    let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0];
    assert!(!is_picture(&j));
    j.resize(5000, 0);
    assert!(is_picture(&j) && !is_picture(&[b'<'; 5000]));
}

#[test]
fn section_names_read_back_from_the_config() {
    for (s, name, _) in SECTIONS {
        assert_eq!(serde_json::from_value::<Section>(json!(name)).unwrap(), s);
        assert_eq!(s.name(), name);
    }
}
