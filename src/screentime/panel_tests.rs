use super::panel::{Shown, TimePanel};
use crate::calendar::dates::Day;
use crate::config::Rgba;
use crate::panels::{Panel, PanelId};
use crate::screentime::App;
use crate::ui::painter::{Painter, shot};

#[test]
fn a_day_the_week_or_today() {
    let mut t = TimePanel::bare();
    assert_eq!(t.days(100), 100..=100);
    t.shown = Shown::Day(97);
    assert_eq!(t.days(100), 97..=97);
    t.shown = Shown::Week;
    assert_eq!(t.days(100), 94..=100);
}

fn filled(p: &mut Painter) -> TimePanel {
    let mut t = TimePanel::bare();
    let today = Day::today().number();
    let apps = [
        ("Browser", '\u{E774}', Rgba(0x2B, 0x7C, 0xD3, 0xFF), 124),
        ("Code editor", '\u{E943}', Rgba(0x3A, 0x8F, 0xB7, 0xFF), 96),
        ("Chat", '\u{E8BD}', Rgba(0x58, 0x65, 0xF2, 0xFF), 41),
        ("Space Racer: Anniversary Edition Remastered", '\u{E7FC}', Rgba(0xD2, 0x5B, 0x3B, 0xFF), 35),
        ("Music", '\u{E8D6}', Rgba(0x1D, 0xA8, 0x5A, 0xFF), 18),
        ("Photos", '\u{EB9F}', Rgba(0xE0, 0x9A, 0x38, 0xFF), 7),
        ("Notepad", '\u{E70B}', Rgba(0x6C, 0x74, 0x80, 0xFF), 0),
    ];
    for (back, part) in [(6, 60), (5, 85), (4, 40), (3, 110), (2, 75), (1, 125), (0, 100)] {
        for (name, _, _, minutes) in apps {
            t.log.add(today - back, &App { name: name.into(), exe: String::new() }, minutes * 600 * part);
        }
    }
    for (name, minutes) in [("Chat", 185), ("Music", 142), ("Browser", 75), ("Code editor", 34)] {
        t.log.add_behind(today, name, minutes * 60_000);
    }
    for (name, glyph, c, _) in apps {
        let icon = shot::app_icon(p, 40, glyph, c);
        t.icons.insert(name.into(), Some(icon));
    }
    t
}

#[test]
#[ignore = "a picture for the README"]
fn picture_screentime() {
    shot::tab(PanelId::ScreenTime, |p, area, hits| filled(p).draw(p, area, hits));
}

#[test]
#[ignore = "pictures to look at"]
fn look_screentime() {
    let small = std::env::var("NP_WIDTH").is_ok_and(|w| w == "520");
    shot::tab(PanelId::ScreenTime, |p, area, hits| {
        let mut t = if small { TimePanel::bare() } else { filled(p) };
        t.shown = if small { Shown::Today } else { Shown::Week };
        t.draw(p, area, hits);
    });
}
