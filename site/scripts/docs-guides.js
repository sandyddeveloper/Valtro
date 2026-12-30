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
          "<strong>Valtro-Store-1.3.9.msix</strong>: Sideloadable Windows 10 (2004+) &amp; 11 MSIX package built with the <code>store</code> feature flag.",
          "<strong>macOS (<code>valtro-mac</code>)</strong>: Run <code>cargo run -p valtro-mac --release</code> or package <code>Valtro-macOS.dmg</code> via <code>package/macos/build_dmg.sh</code>.",
          "<strong>Linux (<code>valtro-linux</code>)</strong>: Run <code>cargo run -p valtro-linux --release</code> on Wayland or X11 (<code>playerctl</code> + <code>wpctl</code>/<code>pactl</code>).",
          "<strong>Valtro-Companion.apk</strong>: Optional Android companion app for same-Wi-Fi notifications, shared folder browse/pull, and remote controls."
        ]
      },
      {
        heading: "Guided First-Run & What's New Catalog",
        items: [
          "On first launch, choose <strong>Everyday</strong>, <strong>Developer</strong>, or <strong>Gamer</strong> (or customize your exact Island tabs) to start with a clean layout.",
          "Whenever a new version installs automatically, Valtro opens the <strong>What's New</strong> catalog highlighting every new feature and fix."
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
          "<strong>Right-side vertical dock &amp; Desktop Apps</strong>: Open the <strong>Apps &amp; Folders</strong> modal from the dock, press <code>Space</code> for instant frosted <strong>Quick Look</strong> file previews, or right-click any item for the context-aware <strong>Open With</strong> glass sheet (with custom <code>.exe</code> pinning).",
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
          "<strong>System Vitals</strong>: Real-time DWM FPS graph (Avg &amp; 1% low), CPU/GPU thermals, RAM bar, and fan / Power Cooldown controls on supported laptops.",
          "<strong>Network &amp; Ping</strong>: Upload/download throughput sparkline, latency ping, Wi-Fi signal strength, and one-click Local/Public IP copy.",
          "<strong>Markets</strong>: Live <strong>Gold</strong>, <strong>Silver</strong>, <strong>Sensex</strong>, <strong>Nifty 50</strong>, and <strong>USD/INR</strong> quotes.",
          "<strong>Bluetooth Fast Switch &amp; Live Battery</strong>, <strong>Eye Care (20-20-20) &amp; Hydration</strong>, and <strong>Dev Ports &amp; GitHub CI</strong> — all reorderable and keyboard-navigable."
        ]
      }
    ]
  },
  {
    id: "notifications",
    category: "Core Features",
    title: "Option B Glass Notifications & Shortcuts",
    lead: "Replace default Windows toast popups with frosted glass cards and bind dynamic global hotkeys to any Valtro action.",
    blocks: [
      {
        heading: "Option B Glass Notification Toasts",
        items: [
          "Captures Windows notifications with hero preview thumbnails, inline action buttons (<strong>Reply</strong>, <strong>Mark Read</strong>, <strong>Snooze</strong>, <strong>Open URL</strong>), hover-to-expand stacking, and swipe-right dismiss.",
          "Supports Valtro's live ambient weather effects (Snowfall, Rain, Blossoms, Embers, Live Weather) and a configurable auto-dismiss timer + searchable History."
        ]
      },
      {
        heading: "Dynamic Custom Global Shortcuts",
        items: [
          "Open <strong>Settings → Shortcuts</strong> to search any action (Play/Pause Music, Next Track, Open Notes, Start Focus, Mute Mic, Toggle Dock) and record your own custom global hotkey."
        ]
      }
    ]
  },
  {
    id: "productivity",
    category: "Core Features",
    title: "Calendar, Notes, Soundscapes & Wallpapers",
    lead: "Built-in daily utilities inside the expanded notch and desktop overlays.",
    blocks: [
      {
        heading: "Included Tabs & Overlays",
        items: [
          "<strong>Calendar &amp; Offline Panchangam</strong>: Sundays, regional government holidays, Amavasai / Pournami, NOAA Sunrise &amp; Sunset, Ekadashi / Pradosham / Sankatahara Chaturthi, and repeating yearly events.",
          "<strong>Notes &amp; Multi-Sticky Todo</strong>: Centered desktop folder modal with clickable <code>- [ ]</code> checklists and drag-between-folders, plus stacked pinned Sticky Paper overlays.",
          "<strong>Spotify Controls &amp; Search</strong>: Launch Spotify (desktop or Web) straight from the Music tab, toggle Shuffle and Loop (Off / All / One), and press Search to query Spotify directly from the island.",
          "<strong>Command Palette (<code>&gt;</code>) &amp; Offline OCR</strong>: Type <code>&gt;</code> in Search to run instant PC &amp; Valtro actions (Lock, Sleep, Empty Recycle Bin, Restart Explorer, 25m Focus), use offline Windows OCR in Clipboard, and auto-blur secrets.",
          "<strong>8K Daily Wallpaper, Soundscapes &amp; New Year Aura</strong>: Automatic daily 8K wallpaper refresh, offline ambient soundscape mixer, live Phone battery badge, and the Pure Frosted Glass New Year countdown on clear desktops."
        ]
      }
    ]
  }
];
