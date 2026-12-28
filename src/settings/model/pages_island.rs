//! General, Appearance, Behaviour, and Popups pages in Settings.

use crate::config::{Dodge, FollowMode, Idle, OpenOn, Rgba, Shape};
use crate::layout::{OPEN_WIDTH_MIN, SLIM_H_MAX, SLIM_H_MIN};
use crate::window::hotkeys::Hotkey;

use super::{Control, Page, ambient_rows, row, slider, toggle};

const ISLAND_KEYS: &[(&str, &str)] = &[("alt+`", k!("Alt+`")), ("ctrl+shift+space", k!("Ctrl+Shift+Space")), ("off", k!("Off"))];

/// Which of `options` is in use; none when config.toml has other keys.
pub(super) fn chosen_key(options: &'static [(&'static str, &'static str)], key: Hotkey) -> &'static str {
    options.iter().find(|(v, _)| key.is(v)).map_or("", |(v, _)| v)
}

/// Returns the core island pages: General, Appearance, Behaviour, Popups, and Sounds.
pub(super) fn island_pages() -> Vec<Page> {
    vec![general_page(), appearance_page(), behaviour_page(), popups_page(), sounds_page()]
}

fn general_page() -> Page {
    Page {
        title: k!("General"),
        glyph: '\u{E713}',
        subtitle: k!("Startup, updates and where the island shows"),
        colour: Rgba(0x8A, 0x8F, 0x98, 0xFF),
        rows: vec![
            row(k!("Start with Windows"), k!("Open Valtro when you sign in"), toggle("general", "start_with_windows", |c| c.general.start_with_windows)),
            row(k!("Look for updates"), k!("Checks GitHub automatically in real time"), toggle("general", "updates", |c| c.general.updates)),
            row(k!("Auto-update"), k!("Download and install new releases automatically"), toggle("general", "auto_update", |c| c.general.auto_update)).dep(k!("Look for updates"), |c| c.general.updates),
            row(
                k!("Show tray icon"),
                k!("Without it, right-click the island for Settings and Quit"),
                toggle("general", "show_tray_icon", |c| c.general.show_tray_icon),
            ),
            row(
                k!("Screen"),
                k!("Which monitor shows the island"),
                Control::Choice {
                    table: "general",
                    key: "follow",
                    options: &[("follow", k!("Follow mouse")), ("primary", k!("Main screen"))],
                    get: |c| match c.general.follow {
                        FollowMode::Primary => "primary",
                        _ => "follow",
                    },
                },
            ).apart(),
            row(k!("Hide in fullscreen"), k!("Games and videos get the whole screen"), toggle("island", "hide_in_fullscreen", |c| c.island.hide_in_fullscreen)),
            row(k!("Always show clock in fullscreen"), k!("Keeps the clock pill visible even when a fullscreen app is open"), toggle("island", "fullscreen_clock", |c| c.island.fullscreen_clock)).dep(k!("Hide in fullscreen"), |c| c.island.hide_in_fullscreen),
            row(
                k!("Over maximised windows"),
                k!("Shrink to a thin line so it never covers tabs"),
                Control::Choice {
                    table: "island",
                    key: "dodge",
                    options: &[("slim", k!("Thin line")), ("off", k!("Keep pill"))],
                    get: |c| if c.island.dodge == Dodge::Slim { "slim" } else { "off" },
                },
            ),
            row(k!("Keep room for the island"), k!("Maximised and snapped windows stop below it"), toggle("island", "reserve", |c| c.island.reserve)).adv(),
            row(k!("Thin line thickness"), k!("How thick the line is over maximised windows"), slider("island", "slim_h", SLIM_H_MIN, SLIM_H_MAX, 1.0, "", |c| c.island.slim_h.clamp(SLIM_H_MIN, SLIM_H_MAX))).adv().dep(k!("Over maximised windows"), |c| c.island.dodge == Dodge::Slim),
            row(
                k!("When nothing is playing"),
                k!("What the closed island shows"),
                Control::Choice {
                    table: "island",
                    key: "idle",
                    options: &[("clock", k!("Clock")), ("line", k!("Thin line")), ("pill", k!("Empty pill")), ("hidden", k!("Hidden"))],
                    get: |c| match c.island.idle {
                        Idle::Clock => "clock",
                        Idle::Line => "line",
                        Idle::Pill => "pill",
                        Idle::Hidden => "hidden",
                    },
                },
            ).apart(),
            row(
                k!("Thin line while music plays"),
                k!("The closed island stays a thin line; hover it to see the music"),
                toggle("island", "music_line", |c| c.island.music_line),
            ),
            row(
                k!("Song title on the closed island"),
                k!("Wider while music plays, with the title and artist beside the cover"),
                toggle("island", "music_title", |c| c.island.music_title),
            ),
            row(
                k!("Time format"),
                k!("12-hour or 24-hour clock format"),
                Control::Choice {
                    table: "general",
                    key: "time_format",
                    options: &[("system", k!("Same as Windows")), ("12h", k!("12-hour")), ("24h", k!("24-hour"))],
                    get: |c| c.general.time_format.as_str(),
                },
            ).apart(),
            row(k!("Automatic weather location"), k!("Detect your current city automatically for the weather"), toggle("widgets", "auto_location", |c| c.widgets.auto_location)),
            row(k!("Text size"), k!("Scale text across the island, wheel, and panels"), slider("general", "text_scale", crate::config::types::TEXT_SCALE_MIN, crate::config::types::TEXT_SCALE_MAX, 5.0, "%", |c| c.general.text_scale.clamp(crate::config::types::TEXT_SCALE_MIN, crate::config::types::TEXT_SCALE_MAX))),
            row(k!("Show advanced settings"), k!("Reveal fine-grained size, timing, and tuning controls"), toggle("general", "show_advanced", |c| c.general.show_advanced)),
            row(k!("Setup guide"), k!("Switch between Everyday, Developer, or Gamer layouts"), Control::SetupGuide),
            row(k!("Language"), k!("Of the words in the island, the dock and Settings"), Control::Language),
        ],
    }
}

fn appearance_page() -> Page {
    let mut rows = vec![
        row(k!("Theme"), k!("Colours of the island"), Control::Themes),
        row(
            k!("Windows accent colour"),
            k!("Themes without an accent of their own use it, and follow when it changes"),
            toggle("general", "windows_accent", |c| c.general.windows_accent),
        ),
        row(
            k!("Chameleon wallpaper accent"),
            k!("Adapts accent and glass highlights to match your desktop wallpaper"),
            toggle("general", "chameleon", |c| c.general.chameleon),
        ),
        row(
            k!("Opacity"),
            k!("Lower shows more of what is behind the island and the dock"),
            slider("island", "opacity", crate::config::OPACITY_MIN, 100.0, 5.0, "%", |c| c.active_theme().opacity()),
        ),
        row(k!("Solid when closed"), k!("Windows behind don't show through; music colours still do"), toggle("island", "solid", |c| c.island.solid)),
    ];
    rows.extend(ambient_rows(
        "island",
        k!("Animated particles and surface effects on the island"),
        |c| c.island.snow,
        |c| c.island.effect.name(),
        |c| c.island.snow_wind,
        |c| c.island.snow_density,
    ));
    rows.extend([
        row(
            k!("Shape"),
            k!("Hanging joins the top edge like a laptop notch"),
            Control::Choice {
                table: "island",
                key: "shape",
                options: &[("hanging", k!("Hanging")), ("floating", k!("Floating"))],
                get: |c| if c.island.shape == Shape::Hanging { "hanging" } else { "floating" },
            },
        ),
        row(k!("Closed width"), "", slider("island", "collapsed_w", 140.0, 320.0, 2.0, "", |c| c.island.collapsed_w)).apart().adv(),
        row(k!("Closed height"), "", slider("island", "collapsed_h", 26.0, 44.0, 1.0, "", |c| c.island.collapsed_h)).adv(),
        row(k!("Clock size"), "", slider("island", "clock_size", crate::config::CLOCK_SIZE_MIN, crate::config::CLOCK_SIZE_MAX, 5.0, "%", |c| c.island.clock_size)),
        row(k!("Open width"), "", slider("island", "expanded_w", OPEN_WIDTH_MIN, 800.0, 10.0, "", |c| c.island.expanded_w)).adv(),
        row(k!("Open height"), "", slider("island", "expanded_h", 200.0, 400.0, 10.0, "", |c| c.island.expanded_h)).adv(),
        row(k!("Closed corners"), "", slider("island", "radius_collapsed", 4.0, 22.0, 1.0, "", |c| c.island.radius_collapsed)).apart().adv(),
        row(k!("Open corners"), "", slider("island", "radius_expanded", 12.0, 40.0, 1.0, "", |c| c.island.radius_expanded)).adv(),
        row(k!("Gap from top"), k!("Floating shape only"), slider("island", "top_offset", 0.0, 24.0, 1.0, "", |c| c.island.top_offset)).adv(),
    ]);
    Page {
        title: k!("Appearance"),
        glyph: '\u{E790}',
        subtitle: k!("Theme, shape and size of the island"),
        colour: Rgba(0xC9, 0x4F, 0xE0, 0xFF),
        rows,
    }
}

fn behaviour_page() -> Page {
    Page {
        title: k!("Behaviour"),
        glyph: '\u{E916}',
        subtitle: k!("How quickly the island opens and closes"),
        colour: Rgba(0xF5, 0x82, 0x2A, 0xFF),
        rows: vec![
            row(
                k!("Open island"),
                k!("Point at the closed island, or click it"),
                Control::Choice {
                    table: "island",
                    key: "open_on",
                    options: &[("hover", k!("Hover")), ("click", k!("Click"))],
                    get: |c| match c.island.open_on {
                        OpenOn::Hover => "hover",
                        OpenOn::Click => "click",
                    },
                },
            ),
            row(
                k!("Open island key"),
                k!("Opens or closes the island from any app"),
                Control::Choice {
                    table: "island",
                    key: "key",
                    options: ISLAND_KEYS,
                    get: |c| chosen_key(ISLAND_KEYS, c.island.key),
                },
            ),
            row(
                k!("Custom shortcuts"),
                k!("Create your own global hotkeys for music, notes, focus, mic, and more"),
                Control::CustomShortcuts,
            ).apart(),
            row(k!("Open after hovering"), k!("How long the pointer rests before it opens"), slider("island", "hover_delay_ms", 0.0, 1000.0, 50.0, " ms", |c| c.island.hover_delay_ms as f32)).adv().dep(k!("Open island"), |c| c.island.open_on == OpenOn::Hover),
            row(k!("Close after leaving"), "", slider("island", "collapse_delay_ms", 100.0, 1500.0, 50.0, " ms", |c| c.island.collapse_delay_ms as f32)).adv(),
            row(k!("Popup time"), k!("How long volume, caps lock… popups stay"), slider("popups", "duration_ms", 800.0, 5000.0, 100.0, " ms", |c| c.popups.duration_ms as f32)),
        ],
    }
}

fn popups_page() -> Page {
    Page {
        title: k!("Popups"),
        glyph: '\u{E7E7}',
        subtitle: k!("What drops down from the island"),
        colour: Rgba(0x7C, 0x5C, 0xF5, 0xFF),
        rows: vec![
            row(k!("Volume"), "", toggle("popups", "volume", |c| c.popups.volume)),
            row(k!("Microphone mute"), "", toggle("popups", "mic", |c| c.popups.mic)),
            row(k!("Caps Lock"), "", toggle("popups", "caps_lock", |c| c.popups.caps_lock)),
            row(k!("Brightness"), "", toggle("popups", "brightness", |c| c.popups.brightness)),
            row(k!("Bluetooth devices"), "", toggle("popups", "bluetooth", |c| c.popups.bluetooth)),
            row(k!("Bluetooth devices disconnecting"), "", toggle("popups", "bluetooth_gone", |c| c.popups.bluetooth_gone)),
            row(k!("Wi-Fi"), k!("When a network connects or disconnects"), toggle("popups", "wifi", |c| c.popups.wifi)),
            row(k!("Notifications"), k!("New notifications drop down from the island"), toggle("popups", "notifications", |c| c.popups.notifications)),
            row(
                k!("Privacy dot & meeting mute"),
                k!("Glowing camera/mic indicators and quick mute chip on the closed pill"),
                toggle("island", "privacy_bar", |c| c.island.privacy_bar),
            ),
        ],
    }
}

fn sounds_page() -> Page {
    use super::super::sounds::SoundTarget;
    Page {
        title: k!("Sounds"),
        glyph: '\u{E767}',
        subtitle: k!("Alarm tones and custom sounds for timers and reminders"),
        colour: Rgba(0xFF, 0x6B, 0x4A, 0xFF),
        rows: vec![
            row(
                k!("Keep ringing until turned off"),
                k!("Repeat timer and reminder alarms until you dismiss or snooze them"),
                toggle("sounds", "repeat_until_off", |c| c.sounds.repeat_until_off),
            ),
            row(
                k!("Chime before calendar events"),
                k!("Play a reminder chime 10 minutes before followed calendar events"),
                toggle("sounds", "calendar_events", |c| c.sounds.calendar_events),
            ),
            row(
                k!("Alert volume"),
                k!("Playback volume for timer, reminder, and custom sounds"),
                slider("sounds", "volume", 10.0, 100.0, 5.0, "%", |c| f32::from(c.sounds.volume.clamp(10, 100))),
            ),
            row(
                k!("Timer sound"),
                k!("Plays when a countdown timer or focus session finishes"),
                Control::Sound(SoundTarget::Timer),
            ),
            row(
                k!("Reminder sound"),
                k!("Plays when a scheduled reminder or calendar event is due"),
                Control::Sound(SoundTarget::Reminder),
            ),
        ],
    }
}
