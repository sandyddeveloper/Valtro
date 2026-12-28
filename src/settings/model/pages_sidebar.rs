//! Centered Half-Circle Wheel triggers, widget locations, closed-pill chips,
//! Battery Charge Alert, and Eye Care settings.

use crate::config::{OpenOn, Rgba};

use super::pages_island::chosen_key;
use super::{Control, Page, row, slider, toggle};

const SIDEBAR_KEYS: &[(&str, &str)] = &[("alt+s", k!("Alt+S")), ("ctrl+shift+b", k!("Ctrl+Shift+B")), ("off", k!("Off"))];
const PLACE_OPTS: &[(&str, &str)] = &[("sidebar", k!("Widget wheel")), ("top", k!("Top Island")), ("both", k!("Both")), ("off", k!("Off"))];
const TRIGGER_OPTS: &[(&str, &str)] = &[("hover", k!("Hover only")), ("click", k!("Click")), ("both", k!("Hover + Click"))];

pub(super) fn sidebar_page() -> Page {
    let pr = |label, desc, key: &'static str| {
        row(label, desc, Control::Choice {
            table: "sidebar",
            key,
            options: PLACE_OPTS,
            get: match key {
                "network" => |c| c.sidebar.network.as_str(),
                "markets" => |c| c.sidebar.markets.as_str(),
                "dev" => |c| c.sidebar.dev.as_str(),
                "bluetooth" => |c| c.sidebar.bluetooth.as_str(),
                "vitals" => |c| c.sidebar.vitals.as_str(),
                _ => |c| c.sidebar.eyecare.as_str(),
            },
        })
    };
    Page {
        title: k!("Sidebar & Live"),
        glyph: '\u{E8F9}',
        subtitle: k!("Centered radial wheel, widget locations, pill chips, charge and eye alerts"),
        colour: Rgba(0x2B, 0x90, 0xD9, 0xFF),
        rows: vec![
            row(k!("Widget wheel"), k!("Centered radial wheel with hover zoom icons"), toggle("sidebar", "enabled", |c| c.sidebar.enabled)),
            row(
                k!("Wheel node interaction"),
                k!("Open connected widget modals on hover, click, or both"),
                Control::Choice {
                    table: "sidebar",
                    key: "trigger",
                    options: TRIGGER_OPTS,
                    get: |c| c.sidebar.trigger.as_str(),
                },
            ).dep(k!("Widget wheel"), |c| c.sidebar.enabled),
            row(k!("Click outside wheel closes"), k!("Close the widget wheel when clicking outside the wheel and its modals"), toggle("sidebar", "click_outside_close", |c| c.sidebar.click_outside_close)).adv().dep(k!("Widget wheel"), |c| c.sidebar.enabled),
            row(
                k!("More in pill opens"),
                k!("Choose whether More (•••) in the pill opens the Widget wheel or an inline Topbar drawer"),
                Control::Choice {
                    table: "sidebar",
                    key: "more_opens",
                    options: &[("sidebar", k!("Widget wheel")), ("topbar", k!("Topbar drawer"))],
                    get: |c| c.sidebar.more_opens.as_str(),
                },
            ),
            row(
                k!("Open wheel on"),
                k!("Rest the cursor on a screen edge, or press your shortcut / tray action"),
                Control::Choice {
                    table: "sidebar",
                    key: "open_on",
                    options: &[("hover", k!("Hover edge")), ("click", k!("Key or tray"))],
                    get: |c| if c.sidebar.open_on == OpenOn::Hover { "hover" } else { "click" },
                },
            ).dep(k!("Widget wheel"), |c| c.sidebar.enabled),
            row(
                k!("Wheel key"),
                k!("Opens or closes the centered widget wheel from any app"),
                Control::Choice { table: "sidebar", key: "key", options: SIDEBAR_KEYS, get: |c| chosen_key(SIDEBAR_KEYS, c.sidebar.key) },
            ).dep(k!("Widget wheel"), |c| c.sidebar.enabled),
            row(k!("Wheel widgets"), k!("Show or hide widgets on the wheel and reorder slots"), Control::WheelOrder).apart().dep(k!("Widget wheel"), |c| c.sidebar.enabled),
            pr(k!("System Vitals location"), k!("Show FPS, thermals and fan controls in Top Island, Widget wheel, or both"), "vitals").apart().adv(),
            pr(k!("Network & IP location"), k!("Throughput sparklines, ping, Wi-Fi dBm, Local and Public IP"), "network").adv(),
            pr(k!("Markets & Sports location"), k!("Live currency, stock, crypto and scoreboard watch"), "markets").adv(),
            pr(k!("Dev Hub location"), k!("Localhost ports, developer tools and GitHub CI status"), "dev").adv(),
            pr(k!("Bluetooth batteries location"), k!("Connected Bluetooth peripherals and battery levels"), "bluetooth").adv(),
            pr(k!("Eye Care status location"), k!("20-20-20 break timer and hydration reminder controls"), "eyecare").adv(),
            row(k!("Download watch on pill"), k!("Show live MB/s progress on the closed top pill while downloading"), toggle("island", "pill_downloads", |c| c.island.pill_downloads)).apart(),
            row(k!("Pinned note on pill"), k!("Keep your pinned scratchpad line visible on the closed top pill"), toggle("island", "pill_note", |c| c.island.pill_note)),
            row(k!("Markets ticker on pill"), k!("Pin a compact FX, crypto, stock or score chip on the closed top pill"), toggle("island", "pill_markets", |c| c.island.pill_markets)),
            row(k!("GitHub CI badge on pill"), k!("Show active workflow runs on the closed top pill"), toggle("island", "pill_ci", |c| c.island.pill_ci)),
            row(k!("Eye Care timer on pill"), k!("Show subtle countdown ring on the closed pill before a break"), toggle("island", "pill_eyecare", |c| c.island.pill_eyecare)),
            row(
                k!("Battery charge alert"),
                k!("Popup and chime when plugged in and reaching 80% or 100%"),
                Control::Choice {
                    table: "popups",
                    key: "charge_alert",
                    options: &[("off", k!("Off")), ("80", k!("At 80%")), ("100", k!("At 100%")), ("both", k!("At 80% & 100%"))],
                    get: |c| c.popups.charge_alert.as_str(),
                },
            ).apart(),
            row(k!("Eye Care (20-20-20) & breaks"), k!("Silently tracks active PC time for gentle look-away breaks"), toggle("eyecare", "enabled", |c| c.eyecare.enabled)),
            row(k!("Look-away interval"), k!("Minutes of active PC use between eye breaks"), slider("eyecare", "work_min", 10.0, 60.0, 5.0, " min", |c| (c.eyecare.work_min.clamp(10, 60) / 5 * 5) as f32)).dep(k!("Eye Care (20-20-20) & breaks"), |c| c.eyecare.enabled),
            row(k!("Break length"), k!("Seconds for each look-away break countdown"), slider("eyecare", "break_sec", 10.0, 60.0, 5.0, " s", |c| (c.eyecare.break_sec.clamp(10, 60) / 5 * 5) as f32)).dep(k!("Eye Care (20-20-20) & breaks"), |c| c.eyecare.enabled),
            row(k!("Hydration & stretch reminder"), k!("Active minutes between gentle water/stretch popups (0 = off)"), slider("eyecare", "hydration_min", 0.0, 90.0, 15.0, " min", |c| (c.eyecare.hydration_min.min(90) / 15 * 15) as f32)).dep(k!("Eye Care (20-20-20) & breaks"), |c| c.eyecare.enabled),
            row(k!("Pause in games, video & calls"), k!("Defer micro-breaks while fullscreen gaming, watching video or on calls"), toggle("eyecare", "pause_busy", |c| c.eyecare.pause_busy)).dep(k!("Eye Care (20-20-20) & breaks"), |c| c.eyecare.enabled),
        ],
    }
}
