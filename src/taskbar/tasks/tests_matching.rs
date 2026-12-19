//! Tests for program matching, versioned updates, web apps, and task eligibility rules.

use std::time::{Duration, Instant};

use super::*;

fn w(h: isize, exe: &str, aumid: Option<&str>) -> TaskWindow {
    TaskWindow { hwnd: h, title: format!("w{h}"), aumid: aumid.map(String::from), exe: exe.into() }
}

fn pin_exe(exe: &str) -> PinKeys {
    PinKeys { aumid: None, exe: Some(exe.into()) }
}

fn keys(t: &TaskList) -> Vec<String> {
    t.groups().iter().map(|g| g.key.clone()).collect()
}

#[test]
fn steams_windows_join_steams_pin_and_its_games_do_not() {
    let pin = r"C:\Program Files (x86)\Steam\steam.exe";
    assert!(same_program(pin, r"C:\Program Files (x86)\Steam\bin\cef\cef.win64\steamwebhelper.exe"));
    assert!(same_program(&pin.to_uppercase(), r"c:\program files (x86)\steam\bin\cef\cef.win7\steamwebhelper.exe"));
    // A game in Steam's folder, whatever its name, is its own app.
    assert!(!same_program(pin, r"C:\Program Files (x86)\Steam\steamapps\common\Game\game.exe"));
    assert!(!same_program(pin, r"C:\Program Files (x86)\Steam\steamapps\common\SteamWorld\steamworld.exe"));
    // Another program's helper, or one in a folder that only starts alike.
    assert!(!same_program(pin, r"C:\Program Files (x86)\Steam\bin\otherwebhelper.exe"));
    assert!(!same_program(pin, r"C:\Program Files (x86)\Steam2\bin\steamwebhelper.exe"));
}

#[test]
fn a_web_app_gets_its_own_button_beside_its_browser_pin() {
    let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    let pin = PinKeys { aumid: Some("Chrome".into()), exe: Some(chrome.into()) };
    assert!(matches_pin(&w(1, chrome, Some("Chrome")), &pin));
    assert!(!matches_pin(&w(2, chrome, Some("Chrome._crx_abcdefghijklmnop")), &pin));
    // Edge's web apps too, and a pin with only the program.
    let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    assert!(!matches_pin(&w(3, edge, Some("MSEdge._crx_abcdefghijklmnop")), &pin_exe(edge)));
    assert!(matches_pin(&w(4, edge, None), &pin_exe(edge)));
    assert!(is_web_app("Chrome._crx_abc") && !is_web_app("Chrome"));
}

#[test]
fn each_pinned_browser_profile_has_its_own_windows() {
    let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    let pin = |id: &str| PinKeys { aumid: Some(id.into()), exe: Some(edge.into()) };
    let (main, work, home) = ("MSEdge", "MSEdge.UserData.Profile1", "MSEdge.UserData.Profile2");
    let windows = |pins: Vec<PinKeys>| {
        let mut t = TaskList::new();
        t.set_pins(pins);
        t.upsert(w(1, edge, Some(work)));
        t.upsert(w(2, edge, Some(main)));
        t.upsert(w(3, edge, Some(home)));
        t.groups().iter().map(|g| (g.pin.is_some(), g.windows.clone())).collect::<Vec<_>>()
    };
    assert_eq!(windows(vec![pin(main), pin(work), pin(home)]), [(true, vec![2]), (true, vec![1]), (true, vec![3])]);
    // One profile pinned: the others aren't its windows.
    assert_eq!(windows(vec![pin(work)]), [(true, vec![1]), (false, vec![2]), (false, vec![3])]);
    // Only the browser pinned: the other profiles still have their own (#173).
    assert_eq!(windows(vec![pin(main)]), [(true, vec![2]), (false, vec![1]), (false, vec![3])]);
}

#[test]
fn without_an_app_id_on_both_sides_the_program_groups_them() {
    let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    let windows = |pin: PinKeys, ids: [Option<&str>; 3]| {
        let mut t = TaskList::new();
        t.set_pins(vec![pin]);
        for (h, id) in (1..).zip(ids) {
            t.upsert(w(h, chrome, id));
        }
        t.groups().iter().map(|g| g.windows.clone()).collect::<Vec<_>>()
    };
    // Pinned as a program, with no profile named: it takes every one's.
    assert_eq!(windows(pin_exe(chrome), [Some("Chrome"), Some("Chrome.UserData.Profile1"), None]), [vec![1, 2, 3]]);
    // Windows that name no app id stay with their program's pin.
    let named = PinKeys { aumid: Some("Chrome".into()), exe: Some(chrome.into()) };
    assert_eq!(windows(named.clone(), [None, None, Some("Chrome")]), [vec![1, 2, 3]]);
    assert_eq!(windows(named, [None, Some(""), Some("Chrome.UserData.Profile1")]), [vec![1, 2], vec![3]]);
}

#[test]
fn an_app_keeps_its_place_when_its_first_window_closes() {
    let mut t = TaskList::new();
    t.upsert(w(1, "code.exe", None));
    t.upsert(w(2, "opera.exe", None));
    t.upsert(w(3, "code.exe", None));
    t.remove(1);
    assert_eq!(keys(&t), ["code.exe", "opera.exe"]);
}

#[test]
fn an_app_keeps_its_place_when_its_id_comes_later() {
    let mut t = TaskList::new();
    t.upsert(w(1, "code.exe", None));
    t.upsert(w(2, "opera.exe", None));
    t.upsert(w(1, "code.exe", Some("Microsoft.VSCode")));
    assert_eq!(keys(&t), ["microsoft.vscode", "opera.exe"]);
}

#[test]
fn a_window_hidden_for_a_moment_comes_back_to_its_place() {
    let mut t = TaskList::new();
    t.upsert(w(1, "code.exe", None));
    t.upsert(w(2, "opera.exe", None));
    t.remove(1);
    t.upsert(w(1, "code.exe", None));
    assert_eq!(keys(&t), ["code.exe", "opera.exe"]);
}

#[test]
fn an_app_opened_again_later_goes_last() {
    let mut t = TaskList::new();
    t.upsert(w(1, "code.exe", None));
    t.upsert(w(2, "opera.exe", None));
    t.remove(1);
    t.forget_gone(Instant::now() + KEEP_PLACE + Duration::from_millis(1));
    t.upsert(w(3, "code.exe", None));
    assert_eq!(keys(&t), ["opera.exe", "code.exe"]);
}

#[test]
fn an_app_that_updates_itself_into_version_folders_stays_one_button() {
    let win = |exe: &str| w(1, exe, None);
    let discord = r"C:\Users\u\AppData\Local\Discord\app-1.0.9213\Discord.exe";
    // A shortcut pin points at the app's updater, beside the version folders.
    assert!(matches_pin(&win(discord), &pin_exe(r"C:\Users\u\AppData\Local\Discord\Update.exe")));
    // A pin made from an older version's window.
    assert!(matches_pin(&win(discord), &pin_exe(r"C:\Users\u\AppData\Local\Discord\app-1.0.9100\Discord.exe")));
    // Another app in that folder, or another app's updater, is not it.
    assert!(!matches_pin(&win(discord), &pin_exe(r"C:\Users\u\AppData\Local\Discord\app-1.0.9100\Helper.exe")));
    assert!(!matches_pin(&win(discord), &pin_exe(r"C:\Users\u\AppData\Local\Slack\Update.exe")));
    // A folder merely named like that elsewhere doesn't join apps.
    assert!(!matches_pin(&win(r"C:\Tools\app-1\Discord.exe"), &pin_exe(r"C:\Other\app-2\Discord.exe")));
}

#[test]
fn version_folders_named_after_the_program_join_its_launcher() {
    let win = |exe: &str| w(1, exe, None);
    let zalo = r"C:\Users\u\AppData\Local\Programs\Zalo\Zalo-26.12.10\Zalo.exe";
    // Its shortcut starts a launcher beside the version folders.
    assert!(matches_pin(&win(zalo), &pin_exe(r"C:\Users\u\AppData\Local\Programs\Zalo\Zalo.exe")));
    // A pin made from an older version's window.
    assert!(matches_pin(&win(zalo), &pin_exe(r"C:\Users\u\AppData\Local\Programs\Zalo\Zalo-26.9.10\Zalo.exe")));
    // Another program there, or one of the same name elsewhere, is not it.
    assert!(!matches_pin(&win(zalo), &pin_exe(r"C:\Users\u\AppData\Local\Programs\Zalo\sl.exe")));
    assert!(!matches_pin(&win(zalo), &pin_exe(r"C:\Other\Zalo.exe")));
    // A folder that isn't a version, or is named after something else.
    assert!(!matches_pin(&win(r"C:\Tools\Zalo-old\Zalo.exe"), &pin_exe(r"C:\Tools\Zalo.exe")));
    assert!(!matches_pin(&win(r"C:\Tools\Other-2.0\Zalo.exe"), &pin_exe(r"C:\Tools\Zalo.exe")));
}
