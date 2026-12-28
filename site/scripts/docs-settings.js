window.VALTRO_SETTINGS = [
  {
    id: "settings-taskbar",
    category: "Settings Reference",
    title: "Taskbar Settings ([taskbar])",
    lead: "Every option in Settings → Taskbar and what it controls in config.toml.",
    rows: [
      ["enabled", "bool", "true", "Replaces the Windows taskbar with Valtro's glass dock."],
      ["style", "enum", "capsules", "Visual style: capsules, macos, or win11."],
      ["shape", "enum", "island", "island floats with a gap; notch hangs flush from the screen edge."],
      ["width", "enum", "fit", "fit sizes to icons; full spans edge-to-edge; maximized expands on maximised windows."],
      ["edge", "enum", "auto", "Screen edge: auto, bottom, top, left, or right."],
      ["vertical_align", "enum", "centre", "Aligns icons on side docks from the centre or top."],
      ["autohide", "bool", "false", "Automatically tucks the dock and reveals it when hovering the screen edge."],
      ["hide", "enum", "maximized", "When autohide is on: apps (any open app), maximized, or always."],
      ["right_handle", "bool", "false", "Shows a centred right-edge icon when apps are open to open the dock vertically on the right."],
      ["under", "bool", "false", "With autohide off, lets maximised windows extend behind the dock."],
      ["monitors", "enum", "all", "Show the dock on all monitors or primary only."],
      ["apps", "enum", "all", "Show all open apps or only windows on that monitor (screen)."],
      ["tray", "enum", "primary", "Show system tray icons on primary or all monitors."],
      ["badges", "bool", "true", "Displays unread notification count badges on app icons."],
      ["start_logo", "enum", "accent", "Start icon colour: accent or windows blue."],
      ["start / search", "bool", "true", "Show Start and Search buttons on the dock."],
      ["mic / network / sound / language / clock", "bool", "true", "Toggle individual status indicators on the right side of the dock."],
      ["net_speed", "bool", "false", "Shows live download/upload speeds beside the network icon every second."],
      ["quick", "enum", "auto", "Quick Settings button: auto (desktops), always, or never."],
      ["battery", "enum", "island", "Clicking battery opens Valtro controls (island) or Windows quick settings."],
      ["wheel_volume", "bool", "false", "Scroll the mouse wheel anywhere over the dock to adjust volume."],
      ["desktop / desktop_line", "bool", "false / true", "Adds a thin Show Desktop strip at the end of the dock."],
      ["clean_desktop / desktop_apps_icon", "bool", "false / false", "Hides Windows desktop icons cleanly and adds an Apps & Folders modal launcher on the dock."],
      ["zoom", "bool", "true", "Magnifies dock icons smoothly under the cursor."],
      ["speed", "enum", "normal", "Dock animation pace: calm, normal, or quick."],
      ["height / icons / gap", "number", "48 / 100 / 8", "Dock thickness (32-72 DIP), icon scale (100-150%), and edge gap (0-24 DIP)."]
    ]
  },
  {
    id: "settings-sidebar",
    category: "Settings Reference",
    title: "Sidebar & Widget Wheel ([sidebar])",
    lead: "Controls for the Radial Widget Wheel, connected modals, and routing.",
    rows: [
      ["enabled", "bool", "true", "Enables the centered Half-Circle Widget Wheel and live pill widgets."],
      ["trigger", "enum", "hover", "Wedge node trigger: hover (hover only), click, or both."],
      ["click_outside_close", "bool", "true", "Closes the wheel with a paper-fold merge into the Pill when clicking outside."],
      ["order", "list", "default", "Reorderable 6-node Widget Wheel layout and visibility toggles."],
      ["vitals / network / markets / bluetooth / eyecare / dev", "enum", "sidebar", "Show each live panel in top (Island), sidebar (Widget Wheel), both, or off."]
    ]
  },
  {
    id: "settings-notch",
    category: "Settings Reference",
    title: "General, Appearance & Notch",
    lead: "Controls for island behaviour, visual theme, popups, and startup.",
    rows: [
      ["startup", "bool", "true", "Launch Valtro automatically when signing in to Windows."],
      ["pause_fullscreen", "bool", "true", "Hides the notch while fullscreen games or videos are active."],
      ["theme", "string", "obsidian", "Active colour palette and glass tint preset."],
      ["opacity", "number", "theme", "Custom backdrop opacity for the island and dock."],
      ["popups.music / popups.phone / popups.calendar", "bool", "true", "Controls whether brief toast popups slide out for tracks, phone alerts, and reminders."],
      ["tabs", "list", "profile", "Order, named tab tags, and visibility of tabs inside the expanded Dynamic Island."],
      ["updates / auto_update", "bool", "true / true", "Checks GitHub Releases every 60s and installs verified updates automatically when idle."],
      ["notifications.custom_toasts", "bool", "true", "Renders Option B frosted-glass toast cards with inline actions and weather effects."],
      ["notifications.replace_windows_banners", "bool", "true", "Suppresses duplicate Windows toast banners while Valtro displays Option B cards."],
      ["notifications.toast_seconds", "number", "5", "Auto-dismiss duration (in seconds) for Option B notification cards."],
      ["shortcuts.custom", "list", "[]", "User-recorded dynamic global hotkeys mapped to Valtro actions."]
    ]
  },
  {
    id: "settings-phone-tools",
    category: "Settings Reference",
    title: "Phone, Widgets & Tools ([phone], [widgets], [taskmgr])",
    lead: "Ports, download paths, sorting, and utility settings.",
    rows: [
      ["phone.enabled", "bool", "true", "Runs the encrypted Wi-Fi companion daemon and Browser QR web-share server."],
      ["phone.port / phone.transfer_port", "u16", "41821 / 41822", "TCP control and file-stream ports (Browser QR uses transfer_port + 1)."],
      ["phone.download_dir", "string", "\"\"", "Custom save folder for received files (defaults to Downloads\\Valtro)."],
      ["phone.auto_open_files", "bool", "false", "Automatically opens incoming files saved from your phone."],
      ["phone.notifications / phone.calls", "bool", "true", "Shows mirrored phone notifications and incoming call controls."],
      ["taskmgr.rows", "number", "8", "Number of processes displayed in the Task Manager tab (4-12)."],
      ["taskmgr.sort", "enum", "cpu", "Sort running processes by cpu or memory usage."],
      ["widgets.temp_unit", "enum", "auto", "Weather temperature unit: auto, c, or f."],
      ["clipboard.max_items", "number", "30", "Maximum history entries retained in Clipboard tab."]
    ]
  }
];
