//! Unit tests for core island, theme, language, and config parsing behavior.

use super::*;

#[test]
fn the_chosen_opacity_goes_for_every_theme_and_keeps_its_colours() {
    let plain = parse("theme = \"black\"").unwrap();
    assert_eq!((plain.active_theme().opacity(), plain.active_theme().chosen), (100.0, false));
    let c = parse("theme = \"black\"\n[island]\nopacity = 60").unwrap();
    assert_eq!((c.active_theme().backdrop, c.active_theme().tint), (Backdrop::Glass, Rgba(0, 0, 0, 153)));
    assert!(c.themes.values().all(|t| t.opacity() == 60.0 && t.chosen));
    assert_eq!(parse("[island]\nopacity = 100").unwrap().active_theme().backdrop, Backdrop::Solid);
    assert_eq!(parse("[island]\nopacity = 0").unwrap().active_theme().opacity(), OPACITY_MIN);
}

#[test]
fn wifi_popups_are_off_until_chosen() {
    assert!(!PopupsCfg::default().wifi);
    assert!(PopupsCfg::default().bluetooth);
    assert!(!PopupsCfg::default().bluetooth_gone);
}

#[test]
fn the_clock_beside_the_music_is_off_until_chosen() {
    assert!(!MusicCfg::default().clock);
    assert!(parse("[music]\nclock = true\n").unwrap().music.clock);
}

#[test]
fn the_music_colour_on_the_island_is_off_until_chosen() {
    assert!(!MusicCfg::default().tint);
    assert!(parse("[music]\ntint = true\n").unwrap().music.tint);
}

#[test]
fn the_tray_icon_shows_until_it_is_turned_off() {
    assert!(parse("").unwrap().general.show_tray_icon);
    assert!(!parse("[general]\nshow_tray_icon = false\n").unwrap().general.show_tray_icon);
}

#[test]
fn the_language_follows_windows_unless_chosen() {
    assert_eq!(parse("").unwrap().general.language, "system");
    assert_eq!(parse("[general]\nlanguage = \"pt-BR\"").unwrap().general.language, "pt-BR");
    let odd = parse("[general]\nlanguage = \"tlh\"").expect("unknown language still loads");
    assert_eq!(crate::i18n::resolve(&odd.general.language, "ja-JP"), crate::i18n::Lang::Ja);
    assert!(parse("[general]\nlanguage = 3").is_err());
}

#[test]
fn empty_text_gives_defaults() {
    let c = parse("").unwrap();
    assert_eq!(c.panels, PANELS);
    assert_eq!(c.theme, "glass");
    assert!(!c.music.lyrics);
    assert_eq!(c.clipboard.max_items, 200);
    assert_eq!(c.island.collapsed_w, 200.0);
    assert_eq!(c.island.shape, Shape::Hanging);
}

#[test]
fn new_tabs_join_an_older_list_once() {
    let panels = |text: &str| parse(text).unwrap().panels;
    assert_eq!(panels("panels = [\"controls\", \"calendar\", \"clipboard\"]"), ["phone", "controls", "calendar", "todo", "notes", "vitals", "shelf", "screentime", "clipboard"]);
    assert_eq!(panels("panels = [\"music\", \"tools\"]"), ["music", "phone", "todo", "notes", "vitals", "tools", "shelf", "screentime"]);
    assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 1"), ["music", "phone", "todo", "vitals", "tools"]);
    assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 2"), ["music", "phone", "vitals", "tools"]);
    assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 3"), ["music", "vitals", "tools"]);
    assert_eq!(panels("panels = [\"music\", \"tools\"]\npanels_version = 4"), ["music", "tools"]);
}

#[test]
fn user_theme_overrides_builtin_and_builtins_remain() {
    let c = parse("[themes.black]\nbackdrop=\"solid\"\ntint=\"#101010\"").unwrap();
    assert_eq!(c.themes["black"].tint, Rgba(0x10, 0x10, 0x10, 0xFF));
    assert!(c.themes.contains_key("glass"));
}

#[test]
fn themes_are_listed_built_in_ones_first() {
    let c = parse("[themes.aqua]\ntint=\"#101010\"").unwrap();
    let names = c.theme_names();
    assert_eq!((names[0], names[1], *names.last().unwrap()), ("wallpaper", "glass", "aqua"));
    assert_eq!(names.len(), c.themes.len());
    assert_eq!(parse("theme = \"ocean\"").unwrap().active_theme().accent, Rgba(0x66, 0xCC, 0xFF, 0xFF));
}

#[test]
fn unknown_key_is_error_with_line() {
    let e = parse("theme = \"glass\"\ntheem = \"x\"").unwrap_err();
    assert_eq!(e.line, Some(2));
}

#[test]
fn bad_color_is_error() {
    assert!(parse("[themes.x]\ntint=\"blue\"").is_err());
}

#[test]
fn reload_keeps_last_good_on_error() {
    let mut holder = ConfigHolder { current: parse("theme=\"black\"").unwrap() };
    assert!(holder.reload("theme = ").is_err());
    assert_eq!(holder.current.theme, "black");
}

#[test]
fn the_island_opens_on_hover_without_a_key_by_default() {
    let island = parse("").unwrap().island;
    assert_eq!(island.open_on, OpenOn::Hover);
    assert!(island.key.is("off"));
    assert_eq!(parse("[island]\nopen_on = \"hover\"\nkey = \"off\"").unwrap().island, island);
}

#[test]
fn the_island_can_open_with_a_click_or_a_key() {
    let island = parse("[island]\nopen_on = \"click\"\nkey = \"alt+`\"").unwrap().island;
    assert_eq!(island.open_on, OpenOn::Click);
    assert!(island.key.is("alt+`"));
}

#[test]
fn the_island_rejects_unknown_ways_to_open() {
    for value in ["double", "Click", ""] {
        assert!(parse(&format!("[island]\nopen_on = \"{value}\"")).is_err());
    }
}

#[test]
fn island_defaults_include_hover_dwell_and_slim_dodge() {
    let i = parse("").unwrap().island;
    assert_eq!(i.hover_delay_ms, 250);
    assert_eq!(i.dodge, Dodge::Slim);
    assert_eq!((i.slim_w, i.slim_h), (120.0, 6.0));
    assert_eq!(parse("[island]\ndodge = \"off\"").unwrap().island.dodge, Dodge::Off);
}

#[test]
fn parse_accepts_utf8_bom_from_editors() {
    assert_eq!(parse("\u{FEFF}theme = \"black\"").unwrap().theme, "black");
}

#[test]
fn unknown_theme_name_falls_back_to_glass() {
    let c = parse("theme=\"nope\"").unwrap();
    assert_eq!(c.active_theme().backdrop, Backdrop::Glass);
}

#[test]
fn clock_size_defaults_to_100_and_clamps_to_100_150() {
    let def = parse("").unwrap().island;
    assert_eq!(def.clock_size, 100.0);
    assert_eq!(def.clock_scale(), 1.0);
    assert_eq!(parse("[island]\nclock_size = 135").unwrap().island.clock_scale(), 1.35);
    assert_eq!(parse("[island]\nclock_size = 50").unwrap().island.clock_scale(), 1.0);
    assert_eq!(parse("[island]\nclock_size = 250").unwrap().island.clock_scale(), 1.5);
}

#[test]
fn closed_lyrics_defaults_off_and_parses() {
    assert!(!parse("").unwrap().music.closed_lyrics);
    assert!(parse("[music]\nclosed_lyrics = true\n").unwrap().music.closed_lyrics);
}

#[test]
fn chameleon_and_rain_auto_ambient_presets_parse_cleanly() {
    let def = parse("").unwrap();
    assert!(!def.general.chameleon);
    assert!(def.general.auto_update);
    assert_eq!(def.general.time_format, TimeFormat::System);
    assert!(def.widgets.auto_location);
    assert!(!parse("[widgets]\nplace = \"London\"\n").unwrap().widgets.auto_location);
    assert!(parse("[widgets]\nplace = \"London\"\nauto_location = true\n").unwrap().widgets.auto_location);

    let cfg = parse(
        "[general]\nchameleon = true\nauto_update = false\ntime_format = \"12h\"\n[island]\neffect = \"rain\"\n[taskbar]\neffect = \"auto\"\n",
    )
    .unwrap();
    assert!(cfg.general.chameleon);
    assert!(!cfg.general.auto_update);
    assert_eq!(cfg.general.time_format, TimeFormat::H12);
    assert_eq!(parse("[general]\ntime_format = \"24h\"\n").unwrap().general.time_format, TimeFormat::H24);
    assert_eq!(cfg.island.effect, AmbientEffect::Rain);
    assert_eq!(cfg.taskbar.effect, AmbientEffect::Auto);

    assert!(def.sounds.repeat_until_off);
    assert!(def.sounds.calendar_events);
    assert_eq!((def.sounds.volume, def.sounds.timer_tone.as_str(), def.sounds.reminder_tone.as_str()), (85, "radar", "chime"));
    let snd = parse("[sounds]\nrepeat_until_off = false\nvolume = 60\ntimer_tone = \"custom\"\ntimer_custom = \"C:\\\\alarm.mp3\"\n").unwrap();
    assert!(!snd.sounds.repeat_until_off);
    assert_eq!((snd.sounds.volume, snd.sounds.timer_tone.as_str(), snd.sounds.timer_custom.as_str()), (60, "custom", "C:\\alarm.mp3"));

    assert_eq!((def.wallpapers.quality, def.wallpapers.keyword.as_str()), (WallpaperQuality::Best8K, ""));
    let wp = parse("[wallpapers]\ndaily = true\nfrom = \"keyword\"\nkeyword = \"avengers\"\nquality = \"native\"\n").unwrap();
    assert_eq!(wp.wallpapers.section(), Some(crate::wallpaper::sources::Section::Keyword));
    assert_eq!((wp.wallpapers.keyword.as_str(), wp.wallpapers.quality), ("avengers", WallpaperQuality::Native));

    assert!(!def.vitals.closed_hud);
    assert!(!def.vitals.power_cooldown);
    assert_eq!((def.vitals.target_c(), def.vitals.clamped_manual_pct(), def.vitals.is_manual()), (55, 80, false));
    let vit = parse("[vitals]\nclosed_hud = true\npower_cooldown = true\ncooldown_target_c = 50\nfan_mode = \"manual\"\nmanual_fan_pct = 90\n").unwrap();
    assert!((vit.vitals.closed_hud && vit.vitals.power_cooldown && vit.vitals.is_manual()));
    assert_eq!((vit.vitals.target_c(), vit.vitals.clamped_manual_pct()), (50, 90));
}

#[test]
fn snow_migration_respects_config_version_and_explicit_choices() {
    let dir = std::env::temp_dir().join(format!("valtro_snow_mig_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let read_cfg = |p: &std::path::Path| parse(&std::fs::read_to_string(p).unwrap_or_default()).unwrap();

    // 1. New install (no config.toml): defaults off.
    let p_new = dir.join("new.toml");
    let _ = std::fs::remove_file(&p_new);
    migrate_snow_at(&p_new);
    let c_new = read_cfg(&p_new);
    assert!(!c_new.island.snow && !c_new.taskbar.snow);

    // 2. Second launch of new install (config_version = 2, no snow keys): stays off.
    let p_second = dir.join("second.toml");
    std::fs::write(&p_second, format!("config_version = {CONFIG_VERSION}\n[general]\nfirst_run_done = true\n")).unwrap();
    migrate_snow_at(&p_second);
    let c_second = read_cfg(&p_second);
    assert!(!c_second.island.snow && !c_second.taskbar.snow);

    // 3. Old config without first_run_done and without snow keys: keeps snow on.
    let p_old_no_fr = dir.join("old_no_fr.toml");
    std::fs::write(&p_old_no_fr, "[general]\nchameleon = true\n").unwrap();
    migrate_snow_at(&p_old_no_fr);
    let c_old_no_fr = read_cfg(&p_old_no_fr);
    assert!(c_old_no_fr.island.snow && c_old_no_fr.taskbar.snow);
    assert_eq!(c_old_no_fr.config_version, CONFIG_VERSION);

    // 4. Old config WITH first_run_done = true and without config_version/snow: still keeps snow on.
    let p_old_fr = dir.join("old_fr.toml");
    std::fs::write(&p_old_fr, "[general]\nfirst_run_done = true\n").unwrap();
    migrate_snow_at(&p_old_fr);
    let c_old_fr = read_cfg(&p_old_fr);
    assert!(c_old_fr.island.snow && c_old_fr.taskbar.snow);
    assert_eq!(c_old_fr.config_version, CONFIG_VERSION);

    // 5. Explicit true / false preserved across both pre-v2 and v2 configs.
    let p_exp = dir.join("explicit.toml");
    std::fs::write(&p_exp, "[island]\nsnow = false\n[taskbar]\nsnow = true\n").unwrap();
    migrate_snow_at(&p_exp);
    let c_exp = read_cfg(&p_exp);
    assert!(!c_exp.island.snow && c_exp.taskbar.snow);
    migrate_snow_at(&p_exp);
    let c_exp2 = read_cfg(&p_exp);
    assert!(!c_exp2.island.snow && c_exp2.taskbar.snow);

    let _ = std::fs::remove_dir_all(&dir);
}
