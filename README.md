<div align="center">
  <img src="res/valtro.svg" width="96" height="96" alt="Valtro logo" />
  <h1>Valtro</h1>
  <p><strong>Versatile Assistant for Live Tools, Reminders &amp; Operations</strong></p>
  <p>A lightweight, native Rust Dynamic Island notch, smart glass taskbar, productivity hub, and phone companion for Windows 11.</p>
  <p><a href="https://sandyddeveloper.github.io/Valtro/">Website</a> · <a href="https://sandyddeveloper.github.io/Valtro/docs.html">Documentation</a> · <a href="https://github.com/sandyddeveloper/Valtro/releases">Releases</a></p>
</div>

---

## Highlights

- **Dynamic Island Notch**: Sits quietly at the top of your screen as a compact pill showing live music, notifications, timers, and system status — point to expand.
- **Smart Glass Dock (Taskbar Replacement)**:
  - Three selectable dock styles: **Frosted Capsules**, **macOS Dock**, and **Win11 Strip**.
  - **Smart Auto-Hide**: Fixed when your desktop is clear, automatically tucks when an app opens, and wakes on edge hover.
  - **Right-Side Vertical Launcher**: Optional centred glass pill on the right edge when apps are open — click to open the taskbar vertically on the right side.
- **All-in-One Productivity Tabs**:
  - **Music & Lyrics**: Now playing controls, album art tinting, and live synced lyrics.
  - **Calendar & Reminders**: ICS feeds, upcoming events, and timely alerts.
  - **Widgets**: Weather, drive usage, countdown timer, and quick controls.
  - **Clipboard & Task Manager**: Instant clipboard history and live process/window controls.
  - **File & Media Tools**: Quick format conversion, PDF/image helpers, and drag-and-drop shelf.
- **Same-Wi-Fi & Bluetooth Phone Companion (`companion/`)**:
  - Native Android & iOS companion apps for notification mirroring, media/volume control, file sharing, and call handoff over local Wi-Fi or Bluetooth HFP.

---

## Installation

### 1. Installer (`Valtro-Setup.exe`)
Download the latest `Valtro-Setup.exe` from [Releases](https://github.com/sandyddeveloper/Valtro/releases).

> **Windows SmartScreen / Smart App Control note:**  
> Because release builds are self-packaged without a commercial EV code-signing certificate, Windows SmartScreen may ask for confirmation once (*More info → Run anyway*), or Smart App Control may block unsigned executables when switched to strict mode.

### 2. Portable (`Valtro-portable-x64.zip`)
Extract and run anywhere — settings are stored alongside the executable.

### 3. Microsoft Store Package (`Valtro-Store-1.3.0.msix`)
Available as a sideloadable `.msix` bundle built with the `store` feature flag.

---

## Building from Source

### Prerequisites
- **Windows 11** (x64)
- **Rust toolchain** (`stable-x86_64-pc-windows-msvc`)
- **Visual Studio 2022 Build Tools** (`Microsoft.VisualStudio.Workload.VCTools` + Windows 10/11 SDK)

### Quick Commands
```powershell
# Build release & install into .\app
powershell -ExecutionPolicy Bypass -File scripts\install.ps1

# Run unit tests (including Store manifest/config checks)
cargo test --features store

# Build Microsoft Store .msix package into dist\
powershell -ExecutionPolicy Bypass -File scripts\store.ps1
```

---

## Repository Layout

| Path | Purpose |
| :--- | :--- |
| `src/` | Core Rust application (notch, glass dock, widgets, controls, phone sync, i18n) |
| `companion/` | Android (`Kotlin`) & iOS (`Swift`) local Wi-Fi / Bluetooth companion apps |
| `res/` | Vector icons, tray assets, and `Valtro` Obsidian Tile branding |
| `package/` | MSIX / Store manifests and packaged visual assets |
| `scripts/` | Build, local install, Store packaging, and release automation scripts |
| `.github/` | Automated Windows CI checks, tag-based release builds, and issue templates |

---

## License

MIT — see [LICENSE](LICENSE).
