window.VALTRO_GUIDES = [
  {
    id: "install",
    category: "Getting Started",
    title: "Installation & Setup",
    lead: "Install the same universal Valtro binary on Windows 10 (build 19041 / 2004+) or Windows 11 in under a minute.",
    blocks: [
      {
        heading: "Download Options",
        items: [
          "<strong>Valtro-Setup.exe</strong>: Universal Windows 10 &amp; 11 installer — installs into <code>%LOCALAPPDATA%\\Programs\\Valtro\\valtro.exe</code>, registers auto-start, and includes real-time auto-updating. Automatically adapts glass backdrop on Windows 10.",
          "<strong>Valtro-portable-x64.zip</strong>: Extract anywhere and run <code>valtro.exe</code>. Settings stay in a local data folder beside the binary.",
          "<strong>Valtro-Store-1.3.6.msix</strong>: Sideloadable Windows 10 (2004+) &amp; 11 MSIX package built with the <code>store</code> feature flag.",
          "<strong>Valtro-Companion.apk</strong>: Optional Android companion app for same-Wi-Fi notifications, shared folder browse/pull, and remote controls."
        ]
      },
      {
        heading: "Windows SmartScreen & Notification Permission",
        items: [
          "If Windows SmartScreen prompts <em>Windows protected your PC</em>, click <strong>More info → Run anyway</strong>. Releases are self-packaged without a paid EV certificate.",
          "During setup, toggle <strong>Notifications in the island</strong> to install Valtro's signed sparse identity package (<code>Valtro.Personal</code>) so Windows grants notification access once."
        ]
      }
    ]
  },
  {
    id: "notch",
    category: "Core Features",
    title: "Dynamic Island Notch",
    lead: "A compact floating pill at the top of your screen that expands on hover or click.",
    blocks: [
      {
        heading: "How the Notch Works",
        items: [
          "When idle, Valtro displays a minimal status pill (clock, now-playing track, active timer, or notification badge).",
          "Point at the pill or click a tab icon to smoothly expand into your productivity hub.",
          "Supports <strong>Music</strong>, <strong>Calendar</strong>, <strong>Widgets</strong>, <strong>Clipboard</strong>, <strong>Task Manager</strong>, <strong>File Tools</strong>, <strong>Phone</strong>, and <strong>Shelf</strong>."
        ]
      }
    ]
  },
  {
    id: "taskbar",
    category: "Core Features",
    title: "Smart Glass Dock & Vertical Bar",
    lead: "Replace the Windows taskbar with a frosted glass dock that hides automatically when apps open.",
    blocks: [
      {
        heading: "Visual Dock Styles",
        items: [
          "<strong>Frosted Capsules</strong>: Separate frosted glass capsules for Start/Search, app icons, and system tray.",
          "<strong>macOS Dock</strong>: Unified floating glass dock with smooth icon zoom under your cursor.",
          "<strong>Win11 Strip</strong>: Clean edge-to-edge or centred Windows 11 glass strip."
        ]
      },
      {
        heading: "Smart Visibility (Fixed vs. Hover)",
        items: [
          "Enable <strong>Auto-hide</strong> and set <strong>Hide the dock</strong> to <code>When any app is open</code>: when no app window is open, the dock stays fixed; as soon as any app opens, it tucks away and slides back up when you hover the edge.",
          "Other hide modes: <code>Over maximised windows</code> (tucks only for maximised/snapped windows) or <code>Always</code>."
        ]
      },
      {
        heading: "Right-Side Vertical Taskbar Icon",
        items: [
          "Turn on <strong>Right-side taskbar icon</strong> in <strong>Settings → Taskbar</strong>.",
          "Whenever an app window is open, a centred glass handle pill appears on the right edge of your screen.",
          "Click the pill to open the taskbar <strong>vertically on the right side</strong>; click the pill again (or close all apps) to tuck it back."
        ]
      }
    ]
  },
  {
    id: "phone",
    category: "Phone Sync",
    title: "Phone Companion & Browser QR",
    lead: "Connect your Android or iPhone over the same Wi-Fi — with or without installing an app.",
    blocks: [
      {
        heading: "Option A: Browser QR (Google Lens / Camera — No App Needed)",
        callout: "<strong>Google Lens &amp; Camera ready:</strong> No app install needed for Browser QR file transfers.",
        steps: [
          "Open the <strong>Phone</strong> tab in Valtro's notch → <strong>Pair</strong> → click <strong>Browser QR</strong>.",
          "Scan the QR code with <strong>Google Lens</strong> or your phone's built-in camera.",
          "Upload files straight to <code>Downloads\\Valtro</code> or download files from your PC in your phone browser."
        ]
      },
      {
        heading: "Option B: Valtro Mobile App (Full Sync)",
        code: "App QR -> perch://pair?v=1&ip=<pc-ip>&p=41821&fp=41822&s=<secret>",
        items: [
          "Install <strong>Valtro-Companion.apk</strong> on Android (or build <code>companion/ios</code> for iOS).",
          "Switch to <strong>App QR</strong>, scan with Valtro Mobile, and confirm the 6-digit PIN.",
          "Unlocks live phone notifications, quick replies, media/volume/ring controls, file browsing, and call signaling over AES-256-GCM Wi-Fi + Bluetooth HFP voice audio."
        ]
      }
    ]
  },
  {
    id: "wheel",
    category: "Core Features",
    title: "Radial Widget Wheel & Live Telemetry",
    lead: "A centered half-circle widget wheel with Lens zoom, connected modals, and fast paper-fold merge into the Pill.",
    blocks: [
      {
        heading: "How the Wheel Works",
        items: [
          "Wake from a screen edge or shortcut to unfold the wheel directly out of the Top Pill.",
          "Hover (or click, configured in <strong>Settings → Sidebar &amp; Live</strong>) any wedge to pop open its connected modal card beside the wheel.",
          "Use the left-side Pill capsule for <strong>Settings</strong> / <strong>Close (✕)</strong>, or click outside to smoothly paper-fold and merge straight back into the Pill."
        ]
      },
      {
        heading: "Included Live Widget Cards",
        items: [
          "<strong>System Vitals</strong>: Real-time FPS graph (Avg &amp; 1% low), CPU/GPU thermals, RAM bar, and fan / Power Cooldown controls on supported laptops.",
          "<strong>Network &amp; Ping</strong>: Upload/download throughput sparkline, latency ping, Wi-Fi signal strength, and one-click Local/Public IP copy.",
          "<strong>Markets</strong>: Live <strong>Gold</strong>, <strong>Silver</strong>, <strong>Sensex</strong>, <strong>Nifty 50</strong>, and <strong>USD/INR</strong> quotes.",
          "<strong>Bluetooth Grid</strong>, <strong>Eye Care (20-20-20) &amp; Hydration</strong>, and <strong>Dev Ports &amp; GitHub CI</strong>."
        ]
      }
    ]
  },
  {
    id: "productivity",
    category: "Core Features",
    title: "Tabs, Tools & Shelf",
    lead: "Built-in daily utilities inside the expanded notch.",
    blocks: [
      {
        heading: "Included Tabs",
        items: [
          "<strong>Music</strong>: Play/pause, skip, seek, album-art accent tinting, and synced lyrics.",
          "<strong>Calendar</strong>: Subscribe to ICS feeds for upcoming agenda items and 10-minute reminder popups.",
          "<strong>Widgets</strong>: Weather forecast, drive free-space rings, and quick countdown timers.",
          "<strong>Clipboard</strong>: Searchable text/image clipboard history with pin & one-click paste.",
          "<strong>Task Manager</strong>: Live CPU/memory monitor sorted by usage with quick End Task.",
          "<strong>File Tools &amp; Shelf</strong>: Drag files onto the notch to stage them, convert audio/image/PDF formats, or capture region screenshots."
        ]
      }
    ]
  }
];
