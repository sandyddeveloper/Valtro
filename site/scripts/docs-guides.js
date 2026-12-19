window.VALTRO_GUIDES = [
  {
    id: "install",
    category: "Getting Started",
    title: "Installation & Setup",
    lead: "Install Valtro on Windows 11 in under a minute using Setup, Portable ZIP, or MSIX.",
    blocks: [
      {
        heading: "Download Options",
        items: [
          "<strong>Valtro-Setup.exe</strong>: Installs into <code>%LOCALAPPDATA%\\Programs\\Valtro\\valtro.exe</code>, creates a Start Menu shortcut, registers auto-start, and supports silent updates.",
          "<strong>Valtro-portable-x64.zip</strong>: Extract anywhere and run <code>valtro.exe</code>. Settings stay in a local data folder beside the binary.",
          "<strong>Valtro-Store-1.3.0.msix</strong>: Sideloadable Windows 11 MSIX package built with the <code>store</code> feature flag.",
          "<strong>Valtro-Companion.apk</strong>: Optional Android companion app for same-Wi-Fi notifications, calls, and remote controls."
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
