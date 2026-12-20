//! Unit tests for `[taskbar]` dock configuration parsing and normalization.

use super::*;

#[test]
fn taskbar_defaults_on_island_clock_48_all_monitors_not_imported() {
    let t = Config::default().taskbar;
    assert!(t.enabled && t.clock && !t.autohide && !t.preview);
    assert_eq!((t.monitors, t.shape, t.edge, t.height, t.pinned.clone()), (BarMonitors::All, BarShape::Island, BarEdge::Auto, 48.0, None));
}

#[test]
fn an_empty_status_order_keeps_the_usual_dock_order() {
    for text in ["", "[taskbar]\nstatus_order = []"] {
        let order = parse(text).unwrap().taskbar.status_order;
        assert!(order.is_empty());
        assert_eq!(resolved_status_order(&order), DEFAULT_STATUS_ORDER);
    }
}

#[test]
fn the_dock_accepts_a_new_order_for_all_its_status_items() {
    use StatusItem::*;
    let t = parse("[taskbar]\nstatus_order = ['clock', 'sound', 'network', 'battery', 'mic', 'tray', 'quick', 'language']").unwrap().taskbar;
    let order = [Clock, Sound, Network, Battery, Mic, Tray, Quick, Language];
    assert_eq!(t.status_order, order);
    assert_eq!(resolved_status_order(&t.status_order), order);
}

#[test]
fn a_repeated_status_item_keeps_its_first_place() {
    use StatusItem::*;
    let t = parse("[taskbar]\nstatus_order = ['sound', 'clock', 'sound', 'tray', 'clock']").unwrap().taskbar;
    assert_eq!(normalize_status_order(&t.status_order), [Sound, Clock, Tray, Mic, Language, Network, Quick, Battery]);
}

#[test]
fn missing_status_items_follow_in_their_usual_order() {
    use StatusItem::*;
    let t = parse("[taskbar]\nstatus_order = ['battery', 'network']").unwrap().taskbar;
    assert_eq!(normalize_status_order(&t.status_order), [Battery, Network, Tray, Mic, Language, Sound, Quick, Clock]);
}

#[test]
fn an_unknown_status_item_is_rejected() {
    assert!(parse("[taskbar]\nstatus_order = ['clock', 'unknown']").is_err());
}

#[test]
fn an_island_dock_gap_defaults_to_8_and_is_clamped() {
    let island = TaskbarCfg { shape: BarShape::Island, ..TaskbarCfg::default() };
    assert_eq!(island.gap_dip(), 8.0);
    assert_eq!(TaskbarCfg { gap: 99.0, ..island }.gap_dip(), 24.0);
}

#[test]
fn the_dock_floats_as_an_island_with_8_dip_gap_by_default() {
    let t = TaskbarCfg::default();
    assert_eq!((t.shape, t.gap_dip()), (BarShape::Island, 8.0));
    let notch = parse("[taskbar]\nshape = \"notch\"\n").unwrap().taskbar;
    assert_eq!((notch.shape, notch.gap_dip()), (BarShape::Notch, 0.0));
}

#[test]
fn the_dock_stays_visible_until_autohide_is_enabled() {
    assert_eq!(TaskbarCfg::default().hiding(), BarHide::Off);
    let hiding = |text: &str| parse(text).unwrap().taskbar.hiding();
    assert_eq!(hiding("[taskbar]\nautohide = true\n"), BarHide::Maximized);
    assert_eq!(hiding("[taskbar]\nautohide = true\nhide = \"apps\"\n"), BarHide::Apps);
    assert_eq!(hiding("[taskbar]\nautohide = true\nhide = \"always\"\n"), BarHide::Always);
    assert_eq!(hiding("[taskbar]\nautohide = false\nhide = \"always\"\n"), BarHide::Off);
    assert!(!TaskbarCfg::default().right_handle);
    assert!(parse("[taskbar]\nright_handle = true\n").unwrap().taskbar.right_handle);
}

#[test]
fn edge_parses_and_defaults_to_auto() {
    assert_eq!(TaskbarCfg::default().edge, BarEdge::Auto);
    assert_eq!(parse("[taskbar]\nedge = \"left\"\n").unwrap().taskbar.edge, BarEdge::Left);
}

#[test]
fn the_dock_fits_its_apps_until_chosen_otherwise() {
    assert_eq!(TaskbarCfg::default().width, BarWidth::Fit);
    for (text, w) in [("fit", BarWidth::Fit), ("full", BarWidth::Full), ("maximized", BarWidth::Maximized)] {
        assert_eq!(parse(&format!("[taskbar]\nwidth = \"{text}\"\n")).unwrap().taskbar.width, w);
    }
}

#[test]
fn the_keyboard_language_shows_and_start_keeps_the_accent_until_chosen() {
    let t = TaskbarCfg::default();
    assert!(t.language);
    assert_eq!(t.start_logo, StartLogo::Accent);
    let c = parse("[taskbar]\nlanguage = false\nstart_logo = \"windows\"\n").unwrap();
    assert!(!c.taskbar.language);
    assert_eq!(c.taskbar.start_logo, StartLogo::Windows);
}

#[test]
fn the_docks_speed_and_show_desktop_are_read() {
    let d = TaskbarCfg::default();
    assert_eq!((d.speed, d.desktop), (BarSpeed::Normal, false));
    let c = parse("[taskbar]\nspeed = \"calm\"\ndesktop = true\n").unwrap();
    assert_eq!((c.taskbar.speed, c.taskbar.desktop), (BarSpeed::Calm, true));
    assert_eq!(parse("[taskbar]\nspeed = \"quick\"\n").unwrap().taskbar.speed, BarSpeed::Quick);
    assert!(BarSpeed::Calm.pace() > BarSpeed::Normal.pace() && BarSpeed::Normal.pace() > BarSpeed::Quick.pace());
    assert_eq!(BarSpeed::Normal.pace(), 1.0);
}

#[test]
fn the_quick_settings_button_takes_the_place_of_a_missing_battery_unless_told() {
    let t = parse("").unwrap().taskbar;
    assert_eq!(t.quick, QuickButton::Auto);
    assert_eq!((QuickButton::Auto.shows(true), QuickButton::Auto.shows(false)), (false, true));
    assert_eq!((QuickButton::Always.shows(true), QuickButton::Never.shows(false)), (true, false));
    assert_eq!(parse("[taskbar]\nquick = \"always\"\n").unwrap().taskbar.quick, QuickButton::Always);
}

#[test]
fn taskbar_section_parses() {
    let c = parse("[taskbar]\nenabled = true\nmonitors = \"primary\"\ngap = 4\nheight = 100\npinned = ['C:\\x.exe']\n").unwrap();
    assert!(c.taskbar.enabled);
    assert_eq!((c.taskbar.monitors, c.taskbar.gap), (BarMonitors::Primary, 4.0));
    assert_eq!(c.taskbar.height_dip(), 72.0);
    assert_eq!(c.taskbar.pinned, Some(vec!["C:\\x.exe".to_string()]));
}

#[test]
fn the_new_dock_and_island_options_default_to_todays_look() {
    let d = parse("").unwrap();
    assert!(d.taskbar.desktop_line);
    assert!(!d.taskbar.under);
    assert!(!d.taskbar.wheel_volume);
    assert!(!d.island.music_line);
    let c = parse("[taskbar]\ndesktop_line = false\nunder = true\nwheel_volume = true\n[island]\nmusic_line = true").unwrap();
    assert!(!c.taskbar.desktop_line && c.taskbar.under && c.taskbar.wheel_volume && c.island.music_line);
}

#[test]
fn only_a_dock_that_stays_and_is_not_floated_over_keeps_room() {
    let room = |toml: &str| parse(toml).unwrap().taskbar.keeps_room();
    assert!(room(""));
    assert!(!room("[taskbar]\nautohide = true"));
    assert!(!room("[taskbar]\nautohide = false\nunder = true"));
}

#[test]
fn the_battery_opens_the_island_unless_windows_is_chosen() {
    assert_eq!(parse("").unwrap().taskbar.battery, BatteryOpens::Island);
    assert_eq!(parse("[taskbar]\nbattery = \"windows\"").unwrap().taskbar.battery, BatteryOpens::Windows);
}

#[test]
fn taskbar_vertical_align_defaults_to_centre_and_parses_top() {
    assert_eq!(parse("").unwrap().taskbar.vertical_align, VerticalAlign::Centre);
    assert_eq!(parse("[taskbar]\nvertical_align = \"top\"\n").unwrap().taskbar.vertical_align, VerticalAlign::Top);
}

#[test]
fn taskbar_style_presets_parse_and_adjust_thickness() {
    assert_eq!(TaskbarCfg::default().style, BarStyle::Capsules);
    assert_eq!(TaskbarCfg::default().effective_height_dip(), 52.0);
    for (text, style, eff) in [
        ("capsules", BarStyle::Capsules, 52.0),
        ("macos", BarStyle::MacOs, 56.0),
        ("win11", BarStyle::Win11, 48.0),
    ] {
        let t = parse(&format!("[taskbar]\nstyle = \"{text}\"\n")).unwrap().taskbar;
        assert_eq!((t.style, t.effective_height_dip()), (style, eff));
        assert_eq!(t.style.as_str(), text);
    }
}

#[test]
fn taskbar_tray_defaults_to_primary_and_parses_all() {
    assert_eq!(parse("").unwrap().taskbar.tray, BarMonitors::Primary);
    assert_eq!(parse("[taskbar]\ntray = \"all\"\n").unwrap().taskbar.tray, BarMonitors::All);
    assert_eq!(parse("[taskbar]\ntray = \"primary\"\n").unwrap().taskbar.tray, BarMonitors::Primary);
}

#[test]
fn clean_desktop_and_apps_modal_defaults_and_parse() {
    let d = TaskbarCfg::default();
    assert!(d.clean_desktop);
    assert!(d.apps_button);
    assert_eq!(d.apps_layout, AppsLayout::Modal);
    let c = parse("[taskbar]\nclean_desktop = false\napps_button = false\napps_layout = \"vertical\"\n").unwrap().taskbar;
    assert!(!c.clean_desktop);
    assert!(!c.apps_button);
    assert_eq!(c.apps_layout, AppsLayout::Vertical);
    assert_eq!(AppsLayout::Modal.as_str(), "modal");
    assert_eq!(AppsLayout::Vertical.as_str(), "vertical");
}

#[test]
fn privacy_bar_and_workspaces_default_on_and_parse() {
    let def = parse("").unwrap();
    assert!(def.island.privacy_bar);
    assert!(def.taskbar.workspaces);
    let custom = parse("[island]\nprivacy_bar = false\n[taskbar]\nworkspaces = false\n").unwrap();
    assert!(!custom.island.privacy_bar);
    assert!(!custom.taskbar.workspaces);
}
