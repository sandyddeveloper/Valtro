//! Taskbar settings page definition.

use crate::config::{BarApps, BarEdge, BarHide, BarMonitors, BarShape, BarSpeed, BarWidth, BatteryOpens, QuickButton, Rgba, StartLogo, VerticalAlign};

use super::{Control, Page, ambient_rows, row, slider, toggle};

/// Returns the Taskbar settings page.
pub(super) fn taskbar_page() -> Page {
    let rows = vec![
            row(
                k!("Use Valtro's taskbar"),
                k!("Hides Windows' taskbar while on. Right-click the dock for Show Windows taskbar."),
                toggle("taskbar", "enabled", |c| c.taskbar.enabled),
            ),
            row(
                k!("Dock style"),
                k!("Choose how the bottom glass dock looks"),
                Control::DockStyles,
            ).apart(),
            row(
                k!("Shape"),
                k!("Hang from the edge like the notch, or float above it"),
                Control::Choice {
                    table: "taskbar",
                    key: "shape",
                    options: &[("notch", k!("Notch")), ("island", k!("Island"))],
                    get: |c| match c.taskbar.shape {
                        BarShape::Notch => "notch",
                        BarShape::Island => "island",
                    },
                },
            ).apart(),
            row(
                k!("Length"),
                k!("Fitted to its apps, or along the whole edge like Windows' taskbar"),
                Control::Choice {
                    table: "taskbar",
                    key: "width",
                    options: &[("fit", k!("Fit")), ("full", k!("Full width")), ("maximized", k!("Full over maximised windows"))],
                    get: |c| match c.taskbar.width {
                        BarWidth::Fit => "fit",
                        BarWidth::Full => "full",
                        BarWidth::Maximized => "maximized",
                    },
                },
            ),
            row(
                k!("Side"),
                k!("The dock sits in the middle of this edge"),
                Control::Choice {
                    table: "taskbar",
                    key: "edge",
                    options: &[("auto", k!("Same as Windows")), ("bottom", k!("Bottom")), ("left", k!("Left")), ("right", k!("Right")), ("top", k!("Top"))],
                    get: |c| match c.taskbar.edge {
                        BarEdge::Auto => "auto",
                        BarEdge::Bottom => "bottom",
                        BarEdge::Left => "left",
                        BarEdge::Right => "right",
                        BarEdge::Top => "top",
                    },
                },
            ),
            row(
                k!("Icons on a side dock"),
                k!("Start at the top and add below, or centred along the side"),
                Control::Choice {
                    table: "taskbar",
                    key: "vertical_align",
                    options: &[("centre", k!("Centred")), ("top", k!("From the top"))],
                    get: |c| match c.taskbar.vertical_align {
                        VerticalAlign::Top => "top",
                        VerticalAlign::Centre => "centre",
                    },
                },
            ),
            row(
                k!("Auto-hide"),
                k!("Push the pointer against the edge to bring the dock back"),
                toggle("taskbar", "autohide", |c| c.taskbar.hiding() != BarHide::Off),
            ).apart(),
            row(
                k!("Hide the dock"),
                k!("With Auto-hide on"),
                Control::Choice {
                    table: "taskbar",
                    key: "hide",
                    options: &[("apps", k!("When any app is open")), ("maximized", k!("Over maximised windows")), ("always", k!("Always"))],
                    get: |c| match c.taskbar.hide {
                        BarHide::Apps => "apps",
                        BarHide::Always => "always",
                        BarHide::Maximized | BarHide::Off => "maximized",
                    },
                },
            ).dep(k!("Auto-hide"), |c| c.taskbar.enabled && c.taskbar.autohide),
            row(
                k!("Right-side taskbar icon"),
                k!("When an app is open, show a centred icon on the right edge to open the taskbar vertically on the right"),
                toggle("taskbar", "right_handle", |c| c.taskbar.right_handle),
            ),
            row(k!("Windows go under the dock"), k!("With Auto-hide off: maximised windows fill the screen"), toggle("taskbar", "under", |c| c.taskbar.under)).dep(k!("Auto-hide"), |c| c.taskbar.enabled && !c.taskbar.autohide),
            row(
                k!("Screens"),
                "",
                Control::Choice {
                    table: "taskbar",
                    key: "monitors",
                    options: &[("all", k!("Every screen")), ("primary", k!("Main screen"))],
                    get: |c| match c.taskbar.monitors {
                        BarMonitors::All => "all",
                        BarMonitors::Primary => "primary",
                    },
                },
            ).apart(),
            row(
                k!("Apps on each screen"),
                k!("With more than one screen"),
                Control::Choice {
                    table: "taskbar",
                    key: "apps",
                    options: &[("all", k!("All apps")), ("screen", k!("Only that screen's"))],
                    get: |c| match c.taskbar.apps {
                        BarApps::All => "all",
                        BarApps::Screen => "screen",
                    },
                },
            ),
            row(
                k!("Tray icons"),
                k!("With more than one screen"),
                Control::Choice {
                    table: "taskbar",
                    key: "tray",
                    options: &[("primary", k!("Main screen")), ("all", k!("Every screen"))],
                    get: |c| match c.taskbar.tray {
                        BarMonitors::Primary => "primary",
                        BarMonitors::All => "all",
                    },
                },
            ),
            row(k!("Unread badges"), k!("Counts an app's new notifications on its icon"), toggle("taskbar", "badges", |c| c.taskbar.badges)).apart(),
            row(
                k!("Start button"),
                k!("The Windows logo in your accent colour, or in Windows' blue"),
                Control::Choice {
                    table: "taskbar",
                    key: "start_logo",
                    options: &[("accent", k!("Accent colour")), ("windows", k!("Windows blue"))],
                    get: |c| if c.taskbar.start_logo == StartLogo::Windows { "windows" } else { "accent" },
                },
            ),
            row(k!("Start on the dock"), k!("Off: the Windows key still opens Start"), toggle("taskbar", "start", |c| c.taskbar.start)),
            row(k!("Search on the dock"), k!("Opens Windows' search"), toggle("taskbar", "search", |c| c.taskbar.search)),
            row(k!("Apps on the dock"), k!("Left-side button for Desktop apps and folders"), toggle("taskbar", "apps_button", |c| c.taskbar.apps_button)),
            row(k!("Workspaces & Window Snap"), k!("Left-side button to switch desktops and snap windows"), toggle("taskbar", "workspaces", |c| c.taskbar.workspaces)),
            row(k!("Clean desktop"), k!("Hide Windows desktop icons while Valtro runs"), toggle("taskbar", "clean_desktop", |c| c.taskbar.clean_desktop)),
            row(
                k!("Apps & Folders layout"),
                k!("Show Desktop items in a grid modal or a vertical list"),
                Control::Choice {
                    table: "taskbar",
                    key: "apps_layout",
                    options: &[("modal", k!("Grid modal")), ("vertical", k!("Vertical"))],
                    get: |c| c.taskbar.apps_layout.as_str(),
                },
            ).dep(k!("Apps on the dock"), |c| c.taskbar.enabled && c.taskbar.apps_button),
            row(k!("Microphone on the dock"), k!("Shows when it's muted or in use; a click opens its settings"), toggle("taskbar", "mic", |c| c.taskbar.mic)),
            row(k!("Network on the dock"), k!("Wi-Fi or cable; a click shows how fast it is"), toggle("taskbar", "network", |c| c.taskbar.network)),
            row(k!("Network speed always shown"), k!("Down and up beside the icon, every second"), toggle("taskbar", "net_speed", |c| c.taskbar.net_speed)).dep(k!("Network on the dock"), |c| c.taskbar.enabled && c.taskbar.network),
            row(k!("Sound on the dock"), k!("Its level; a click opens the volume, the wheel over it turns it"), toggle("taskbar", "sound", |c| c.taskbar.sound)),
            row(k!("Keyboard language"), k!("Shown when you have more than one; a click switches"), toggle("taskbar", "language", |c| c.taskbar.language)),
            row(
                k!("Battery opens"),
                k!("Valtro's controls on the island, or Windows' quick settings"),
                Control::Choice {
                    table: "taskbar",
                    key: "battery",
                    options: &[("island", k!("Island")), ("windows", k!("Windows"))],
                    get: |c| if c.taskbar.battery == BatteryOpens::Windows { "windows" } else { "island" },
                },
            ),
            row(
                k!("Quick settings button"),
                k!("Volume, Wi-Fi and more in one click"),
                Control::Choice {
                    table: "taskbar",
                    key: "quick",
                    options: &[("auto", k!("Desktop PCs only")), ("always", k!("Always")), ("never", k!("Never"))],
                    get: |c| match c.taskbar.quick {
                        QuickButton::Auto => "auto",
                        QuickButton::Always => "always",
                        QuickButton::Never => "never",
                    },
                },
            ),
            row(k!("Clock on the dock"), k!("The notch already shows the time when nothing is playing"), toggle("taskbar", "clock", |c| c.taskbar.clock)),
            row(k!("Volume with the wheel"), k!("Scroll over the dock to turn the volume"), toggle("taskbar", "wheel_volume", |c| c.taskbar.wheel_volume)),
            row(k!("Show desktop"), k!("A thin strip at the end of the dock"), toggle("taskbar", "desktop", |c| c.taskbar.desktop)),
            row(k!("Line on Show desktop"), k!("Without it, the strip lights up only under the pointer"), toggle("taskbar", "desktop_line", |c| c.taskbar.desktop_line)).dep(k!("Show desktop"), |c| c.taskbar.enabled && c.taskbar.desktop),
            row(k!("Icon zoom"), k!("Icons grow under the pointer"), toggle("taskbar", "zoom", |c| c.taskbar.zoom)).apart(),
        ];
    let mut page_rows = Vec::new();
    page_rows.extend(rows);
    page_rows.extend(ambient_rows(
        "taskbar",
        k!("Animated particles and surface effects on the dock"),
        |c| c.taskbar.snow,
        |c| c.taskbar.effect.name(),
        |c| c.taskbar.snow_wind,
        |c| c.taskbar.snow_density,
    ));
    page_rows.extend([
            row(
                k!("Animation speed"),
                k!("How fast the dock moves"),
                Control::Choice {
                    table: "taskbar",
                    key: "speed",
                    options: &[("calm", k!("Calm")), ("normal", k!("Normal")), ("quick", k!("Quick"))],
                    get: |c| match c.taskbar.speed {
                        BarSpeed::Calm => "calm",
                        BarSpeed::Normal => "normal",
                        BarSpeed::Quick => "quick",
                    },
                },
            ),
            row(k!("Size"), k!("How thick the dock is"), slider("taskbar", "height", 32.0, 72.0, 2.0, "", |c| c.taskbar.height_dip())),
            row(k!("Icon size"), k!("How large the app icons are"), slider("taskbar", "icons", 100.0, 150.0, 10.0, "%", |c| c.taskbar.icons.clamp(100.0, 150.0))),
            row(k!("Gap from edge"), k!("Space between an island dock and the screen edge"), slider("taskbar", "gap", 0.0, 24.0, 1.0, "", |c| c.taskbar.gap.clamp(0.0, 24.0))).dep(k!("Shape"), |c| c.taskbar.enabled && c.taskbar.shape == BarShape::Island),
        ]);
    for r in page_rows.iter_mut().skip(1) {
        if r.requires.is_none() {
            r.requires = Some(super::Dep { parent: k!("Use Valtro's taskbar"), check: |c| c.taskbar.enabled });
        }
    }
    Page {
        title: k!("Taskbar"),
        glyph: '\u{E75B}',
        subtitle: k!("Valtro's own dock"),
        colour: Rgba(0x2F, 0x7F, 0xEA, 0xFF),
        rows: page_rows,
    }
}
