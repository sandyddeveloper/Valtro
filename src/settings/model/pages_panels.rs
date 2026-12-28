//! Tabs, AI, Music, Calendar, Clipboard, Notifications, and Data & about pages.

use crate::config::{PANELS, Rgba, SortBy};
use crate::panels::PanelId;

use super::pages_island::chosen_key;
use super::{Control, Page, row, slider, toggle};

const SEARCH_KEYS: &[(&str, &str)] = &[("alt+space", k!("Alt+Space")), ("ctrl+space", k!("Ctrl+Space")), ("off", k!("Off"))];
const SHOT_KEYS: &[(&str, &str)] = &[("ctrl+printscreen", k!("Ctrl+Print Screen")), ("ctrl+shift+s", k!("Ctrl+Shift+S")), ("off", k!("Off"))];

/// What to say about a tab besides its name.
fn panel_words(id: PanelId) -> &'static str {
    match id {
        PanelId::ScreenTime => k!("Off: nothing is counted. It never leaves your PC."),
        _ => "",
    }
}

/// Returns the panel-specific and about pages.
pub(super) fn panel_pages() -> Vec<Page> {
    vec![tabs_page(), ai_page(), music_page(), calendar_page(), clipboard_page(), notifications_page(), phone_page(), data_about_page()]
}

fn tabs_page() -> Page {
    Page {
        title: k!("Tabs"),
        glyph: '\u{E8A9}',
        subtitle: k!("Which tabs the open island has, and their keys"),
        colour: Rgba(0x13, 0xAF, 0xA8, 0xFF),
        rows: PANELS.iter().filter_map(|name| PanelId::from_config_name(name).map(|id| row(id.title(), panel_words(id), Control::Panel(name))))
            .chain([
                row(
                    k!("Search key"),
                    k!("Opens the Search tab from any app"),
                    Control::Choice {
                        table: "search",
                        key: "key",
                        options: SEARCH_KEYS,
                        get: |c| chosen_key(SEARCH_KEYS, c.search.key),
                    },
                ).apart(),
                row(
                    k!("Screenshot key"),
                    k!("Pick an area or a window, from any app"),
                    Control::Choice {
                        table: "screenshots",
                        key: "key",
                        options: SHOT_KEYS,
                        get: |c| chosen_key(SHOT_KEYS, c.screenshots.key),
                    },
                ),
                row(k!("Copy screenshots"), k!("Ready to paste; each one is saved in your Screenshots folder too"), toggle("screenshots", "copy", |c| c.screenshots.copy)),
                row(k!("Preview files with Space"), k!("In Explorer and on the desktop; arrow keys go on, Space or Esc closes"), toggle("preview", "enabled", |c| c.preview.enabled)).apart(),
                row(k!("New wallpaper every day"), k!("From the section you switch \"Daily\" on for in the Wallpapers tab"), toggle("wallpapers", "daily", |c| c.wallpapers.daily)),
                row(
                    k!("Wallpaper resolution"),
                    k!("Save up to 8K resolution when available, or fit your screen size"),
                    Control::Choice {
                        table: "wallpapers",
                        key: "quality",
                        options: &[("best8k", k!("Best up to 8K")), ("native", k!("Screen size"))],
                        get: |c| c.wallpapers.quality.name(),
                    },
                ),
                row(
                    k!("Temperature"),
                    k!("For the weather in the Widgets tab"),
                    Control::Choice {
                        table: "widgets",
                        key: "units",
                        options: &[("auto", k!("Auto")), ("celsius", "°C"), ("fahrenheit", "°F")],
                        get: |c| c.widgets.units.name(),
                    },
                ),
                row(
                    k!("Closed-pill FPS & Heat HUD"),
                    k!("Show compact FPS and temperature readout on the closed island pill"),
                    toggle("vitals", "closed_hud", |c| c.vitals.closed_hud),
                ).apart(),
                row(
                    k!("Power Cooldown fallback"),
                    k!("On laptops without OEM fan control, use Windows Active cooling and CPU cap for Cooldown"),
                    toggle("vitals", "power_cooldown", |c| c.vitals.power_cooldown),
                ),
                row(
                    k!("Cooldown target"),
                    k!("Stop Cooldown automatically once system temperature cools below this target"),
                    slider("vitals", "cooldown_target_c", 40.0, 80.0, 5.0, "°C", |c| c.vitals.target_c() as f32),
                ).dep(k!("Power Cooldown fallback"), |c| c.vitals.power_cooldown),
                row(k!("Task Manager rows"), k!("Apps listed in the Task Manager tab"), slider("taskmgr", "rows", 4.0, 12.0, 1.0, "", |c| c.taskmgr.rows as f32)).apart(),
                row(
                    k!("Task Manager order"),
                    "",
                    Control::Choice {
                        table: "taskmgr",
                        key: "sort",
                        options: &[("cpu", k!("CPU")), ("memory", k!("Memory"))],
                        get: |c| if c.taskmgr.sort == SortBy::Memory { "memory" } else { "cpu" },
                    },
                ),
            ])
            .collect(),
    }
}

fn ai_page() -> Page {
    Page {
        title: k!("AI"),
        glyph: '\u{E99A}',
        subtitle: k!("Which assistants the AI tab shows"),
        colour: Rgba(0x6E, 0x5B, 0xF0, 0xFF),
        rows: vec![
            row(k!("Assistants"), k!("Click one to show or hide it in the AI tab"), Control::AiAssistants),
            row(k!("Add your own"), k!("AI apps on this PC, a website, or any program"), Control::AiAdd),
        ],
    }
}

fn music_page() -> Page {
    Page {
        title: k!("Music"),
        glyph: '\u{E8D6}',
        subtitle: k!("Lyrics and colours while something plays"),
        colour: Rgba(0xF0, 0x48, 0x7F, 0xFF),
        rows: vec![
            row(
                k!("Synced lyrics"),
                k!("Fetched from LRCLIB using only the song title and artist"),
                toggle("music", "lyrics", |c| c.music.lyrics),
            ),
            row(
                k!("Lyrics on closed island"),
                k!("Show the current line on the closed island while playing"),
                toggle("music", "closed_lyrics", |c| c.music.closed_lyrics),
            ).dep(k!("Synced lyrics"), |c| c.music.lyrics),
            row(k!("Island in the music's colour"), k!("While something plays"), toggle("music", "tint", |c| c.music.tint)),
            row(k!("Clock while music plays"), k!("On the closed island, between the cover and the bars"), toggle("music", "clock", |c| c.music.clock)),
            row(k!("Only icons on the buttons"), k!("Under the record: the apps' icons, without their names"), toggle("music", "icons_only", |c| c.music.icons_only)),
            row(k!("Player to follow"), k!("When several apps have music, the island shows this one"), Control::Player),
        ],
    }
}

fn calendar_page() -> Page {
    Page {
        title: k!("Calendar"),
        glyph: '\u{E787}',
        subtitle: k!("Events from the calendars you use"),
        colour: Rgba(0xE8, 0x45, 0x45, 0xFF),
        rows: vec![
            row(k!("Your calendars"), k!("Google Calendar, Outlook or Todoist, by their secret link"), Control::Calendars),
            row(k!("A note before events"), k!("On the island, 10 minutes before each one starts"), toggle("calendar", "notes", |c| c.calendar.notes)),
            row(
                k!("Sundays & government holidays"),
                k!("Highlight Sundays and regional public holidays in red"),
                toggle("calendar", "show_holidays", |c| c.calendar.show_holidays),
            ),
            row(
                k!("Amavasai & Pournami"),
                k!("Mark New Moon (Amavasai) and Full Moon (Pournami) dates"),
                toggle("calendar", "show_moon_phases", |c| c.calendar.show_moon_phases),
            ),
            row(
                k!("Special & observance days"),
                k!("Show Valentine's Day, Women's Day, Mother's Day and regional days"),
                toggle("calendar", "show_special_days", |c| c.calendar.show_special_days),
            ),
            row(
                k!("Holiday region"),
                k!("Auto uses your Windows country; pick a region for government holidays"),
                Control::Choice {
                    table: "calendar",
                    key: "holiday_country",
                    options: &[("", k!("Auto")), ("IN", k!("India")), ("US", k!("United States")), ("GB", k!("UK")), ("CA", k!("Canada")), ("AU", k!("Australia")), ("SG", k!("Singapore"))],
                    get: |c| match c.calendar.holiday_country.as_str() {
                        "IN" => "IN", "US" => "US", "GB" => "GB", "CA" => "CA", "AU" => "AU", "SG" => "SG", _ => "",
                    },
                },
            ),
        ],
    }
}

fn clipboard_page() -> Page {
    Page {
        title: k!("Clipboard"),
        glyph: '\u{E77F}',
        subtitle: k!("What you copy, kept for later"),
        colour: Rgba(0xE3, 0x9D, 0x12, 0xFF),
        rows: vec![
            row(k!("Clipboard history"), k!("Keep what you copy"), toggle("clipboard", "enabled", |c| c.clipboard.enabled)),
            row(k!("Paste on click"), k!("Clicking an item also pastes it where you were typing"), toggle("clipboard", "paste_on_click", |c| c.clipboard.paste_on_click)).dep(k!("Clipboard history"), |c| c.clipboard.enabled),
            row(k!("Keep password copies"), k!("Hidden on screen and encrypted for your Windows account"), toggle("clipboard", "capture_private", |c| c.clipboard.capture_private)).dep(k!("Clipboard history"), |c| c.clipboard.enabled),
            row(k!("Items to keep"), k!("Pinned items are always kept"), slider("clipboard", "max_items", 20.0, 500.0, 10.0, "", |c| c.clipboard.max_items as f32)).dep(k!("Clipboard history"), |c| c.clipboard.enabled),
            row(k!("Apps not kept"), k!("Their copies stay out of the history"), Control::Skipped).dep(k!("Clipboard history"), |c| c.clipboard.enabled),
        ],
    }
}

fn notifications_page() -> Page {
    Page {
        title: k!("Notifications"),
        glyph: '\u{EA8F}',
        subtitle: k!("Windows notifications in the island"),
        colour: Rgba(0x2E, 0xAD, 0x5B, 0xFF),
        rows: vec![
            row(k!("Show notifications"), k!("Mirror Windows notifications in the island"), toggle("notifications", "enabled", |c| c.notifications.enabled)),
            row(
                k!("Floating glass toasts"),
                k!("Show Valtro's Option B corner glass cards instead of pill popups"),
                toggle("notifications", "custom_toasts", |c| c.notifications.custom_toasts),
            ).dep(k!("Show notifications"), |c| c.notifications.enabled),
            row(
                k!("Replace Windows banners"),
                k!("Hide native Win 10/11 banners and restore them when turned off"),
                toggle("notifications", "replace_windows_banners", |c| c.notifications.replace_windows_banners),
            ).dep(k!("Floating glass toasts"), |c| c.notifications.enabled && c.notifications.custom_toasts),
            row(
                k!("Toast visible duration"),
                k!("Seconds before auto-hide (0 keeps it until dismissed; pauses on hover)"),
                slider("notifications", "duration_sec", 0.0, 30.0, 1.0, " s", |c| c.notifications.duration_sec as f32),
            ).dep(k!("Floating glass toasts"), |c| c.notifications.enabled && c.notifications.custom_toasts),
            row(
                k!("Max stacked toasts"),
                k!("How many glass cards show at once in the bottom-right corner"),
                slider("notifications", "max_visible", 1.0, 4.0, 1.0, "", |c| c.notifications.max_visible as f32),
            ).dep(k!("Floating glass toasts"), |c| c.notifications.enabled && c.notifications.custom_toasts),
            row(
                k!("Keep notification history"),
                k!("Save arrived notifications locally so you can review or clear them"),
                toggle("notifications", "keep_history", |c| c.notifications.keep_history),
            ).dep(k!("Show notifications"), |c| c.notifications.enabled),
            row(
                k!("History items to keep"),
                k!("Oldest items are pruned automatically beyond this count"),
                slider("notifications", "max_history", 25.0, 300.0, 25.0, "", |c| c.notifications.max_history as f32),
            ).dep(k!("Keep notification history"), |c| c.notifications.enabled && c.notifications.keep_history),
            row(
                k!("Pause in fullscreen"),
                k!("Suppress transient toast cards while gaming or watching fullscreen video"),
                toggle("notifications", "pause_in_fullscreen", |c| c.notifications.pause_in_fullscreen),
            ).dep(k!("Show notifications"), |c| c.notifications.enabled),
            row(
                k!("Pop up when Windows' banners are off"),
                k!("Turn off an app's banners in Windows to see it only here"),
                toggle("notifications", "without_banners", |c| c.notifications.without_banners),
            ).dep(k!("Show notifications"), |c| c.notifications.enabled),
            row(k!("Muted apps"), k!("These never pop up"), Control::Muted).dep(k!("Show notifications"), |c| c.notifications.enabled),
        ],
    }
}

fn phone_page() -> Page {
    Page {
        title: k!("Phone"),
        glyph: '\u{E8EA}',
        subtitle: k!("Android & iOS over same Wi-Fi and Bluetooth"),
        colour: Rgba(0x38, 0xBD, 0xF8, 0xFF),
        rows: vec![
            row(k!("Connect on same Wi-Fi"), k!("Allow Android and iPhone companions to link on local Wi-Fi"), toggle("phone", "enabled", |c| c.phone.enabled)),
            row(k!("Mobile notifications"), k!("Show phone alerts in the Phone tab and reply inline"), toggle("phone", "notifications", |c| c.phone.notifications)).dep(k!("Connect on same Wi-Fi"), |c| c.phone.enabled),
            row(k!("Call alerts in island"), k!("Show incoming call pill with Answer, Decline, and BT audio status"), toggle("phone", "call_popups", |c| c.phone.call_popups)).dep(k!("Connect on same Wi-Fi"), |c| c.phone.enabled),
            row(k!("Popup banners"), k!("Pop the closed island open for mobile notifications and received files"), toggle("popups", "phone", |c| c.popups.phone)).dep(k!("Connect on same Wi-Fi"), |c| c.phone.enabled),
            row(k!("Auto-open received files"), k!("Open files pushed from your phone automatically after saving"), toggle("phone", "auto_open_files", |c| c.phone.auto_open_files)).dep(k!("Connect on same Wi-Fi"), |c| c.phone.enabled),
            row(k!("Pairing & Bluetooth voice"), k!("Use Phone tab in the island for QR pairing; pair Windows Bluetooth for call voice"), Control::PhoneBridge).dep(k!("Connect on same Wi-Fi"), |c| c.phone.enabled),
        ],
    }
}

fn data_about_page() -> Page {
    Page {
        title: k!("Data & about"),
        glyph: '\u{E946}',
        subtitle: k!("Where things are kept, and the version"),
        colour: Rgba(0xA0, 0x71, 0x4F, 0xFF),
        rows: vec![
            row(k!("Data folder"), k!("Settings and clipboard history live here"), Control::DataFolder),
            row(k!("Show What's New after updates"), k!("Open the release catalog once after upgrading to a newer version"), toggle("general", "show_whats_new", |c| c.general.show_whats_new)),
            row(k!("Updates"), "", Control::Updates),
        ],
    }
}
