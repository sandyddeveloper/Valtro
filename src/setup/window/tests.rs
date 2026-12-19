use std::path::PathBuf;

use super::super::identity::Outcome;
use super::render::{H, Hit, Page, W, build, draw, installed_page};
use crate::settings::window::aurora;

fn hits(name: &str, page: &Page) -> Vec<Hit> {
    let mut hits = Vec::new();
    crate::ui::painter::shot::take(name, W as u32, H as u32, |p| {
        aurora(p, W, H);
        draw(p, page, &mut hits);
    });
    assert!(hits.iter().all(|(r, _)| r.x >= 0.0 && r.x + r.w <= W && r.y + r.h <= H));
    hits.into_iter().map(|(_, h)| h).collect()
}

/// Run with NP_SHOTS set to look at them.
#[test]
fn each_page_offers_what_can_be_done() {
    let dir = PathBuf::from(r"C:\Users\You\AppData\Local\Programs\PixelPerch");
    assert_eq!(hits("setup-install", &Page::Install { dir: dir.clone(), notifications: true }), [Hit::Folder, Hit::Switch, Hit::Main]);
    assert_eq!(hits("setup-remove", &Page::remove(dir)), [Hit::Switch, Hit::Main]);
    assert_eq!(hits("setup-busy", &Page::Busy("Installing…")), []);
    assert_eq!(hits("setup-done", &installed_page(Ok(Some(Outcome::Declined)))), [Hit::Main]);
}

#[test]
fn the_app_runs_even_without_notifications() {
    assert!(matches!(installed_page(Ok(Some(Outcome::Failed("no".into())))), Page::Done(_, t) if t.contains("no. You can do it later")));
    assert!(matches!(installed_page(Err("full".into())), Page::Trouble(t) if t == "full"));
    assert!(build() >= 10000);
}
