# FLOAT

A Dynamic Island for Windows.

FLOAT is a lightweight MacBook-style notch for Windows. It hangs from the top of your screen and brings media controls, a live audio visualizer, Windows notifications, a volume HUD and quick settings into one place.

## FLOAT v3.3.0

Works with [TIDE](https://github.com/Sahaj1207/TIDE): timers and notes typed in its Search land on the island. Plus, from 3.2: Mac glass, Apple's corners and motion, and search inside documents. Plus, from 3.1: the time (and date) on the idle island, and FLOAT's own icon. Plus, from 3.0: a new Settings window, your data saved with daily backups and export, a What's new card after updates, Copy diagnostics, and a lighter, sturdier island. Plus, from 2.3: Clipboard superpowers (paste history and pinned snippets anywhere with Ctrl+Alt+V), mic mute, earbud battery, Quick Notes and commands in search. Plus, from 2.2: Focus Sessions that turn the island into your current task, a meeting countdown with Join, and Copy Text from Anything (Live Text for Windows). Plus, from 2.1: search apps, files and settings right from the island, a detached pill shape, download and call activities, mouse and touch controls, and updates from inside the app. See [CHANGELOG.md](CHANGELOG.md) for everything that changed.

---

## ✨ Features

- **Search in the Island**: Find apps, Settings pages, files and folders, documents by the words inside them (from the Windows Search index), and get instant sums and unit conversions. Press Ctrl+Y on a file for a Quick Look preview. Open it with the search icon, Alt+Space (when free), or just start typing in the open panel. Everything is searched locally.
- **Dynamic Island or Notch**: By default a black pill just below the top edge, like the new MacBook Pro; or, in Settings, a notch flush with the top edge. It grows to fit whatever is live: music, notifications, downloads, calls.
- **Optional Orb Mode**: Prefer a floating circle? Set Idle Behavior to Orb and the island shrinks to a 48×48 orb after ~3 seconds untouched.
- **Interactive Awakening**: Hovering over or interacting with the Orb smoothly restores the active compact pill.
- **Spotify & Windows GSMTC Media Integration**: Universal support for Spotify, Apple Music, YouTube, and browser playback via Windows Global System Media Transport Controls.
- **Live Audio Visualizer**: The equalizer bars follow the actual sound playing (WASAPI loopback, low/mid/high bands), falling back to a gentle animation when output is muted.
- **Album-Art Accent**: The equalizer, progress bar and a soft glow under the notch take on the dominant color of the current album art.
- **Continuous Title Marquee**: Long track titles smoothly scroll in a continuous loop without clipping.
- **Album Artwork**: Embedded album art displayed with fluid cross-fades.
- **Playback Controls**: Instant play/pause, next track, previous track, and interactive timeline scrubbing.
- **Universal Windows Notifications**: Directly integrates with Windows `UserNotificationListener` to detect system and app toast notifications (WhatsApp, Discord, Slack, Outlook, Notepad, etc.).
- **3.5-Second Notification Preview**: Incoming notifications trigger an automatic ~3.5-second island banner expansion.
- **State Restoration**: After 3.5 seconds, FLOAT automatically returns to the exact state it was in before the notification arrived (Spotify player, compact pill, or ambient orb).
- **Persistent Notification Center**: Notifications survive the temporary preview and remain stored in a dedicated Notification Section until dismissed.
- **Notification Count Badge**: Real-time unread count badge in the surface navigation bar.
- **Scrollable Notification List**: Scroll container with fixed headers and custom slim glass scrollbars.
- **Individual Dismissal & Clear All**: Dismiss single notifications with one click or clear the entire history at once.
- **Live Activities & Split Island**: When two things are live at once (for example a notification arrives while music plays), the top one owns the pill and the other detaches into a bubble beside it, Dynamic Island style.
- **Click-Through Window**: Only the island itself catches the mouse; the space around it passes clicks to the apps underneath, and morphs never resize the native window.
- **Hide in Fullscreen**: The island gets out of the way of fullscreen games, videos and presentations.
- **Real Liquid Glass**: A native compositor backdrop blurs whatever is actually behind the island, shaped to it and updated every frame, with lit edges and gloss drawn on top. No screen capture, so it costs no CPU and FLOAT still appears in screenshots.
- **Notch or Floating Pill**: Docked at the top edge it is the black notch. Drag it off and it becomes a floating glass pill you can park anywhere; drop it back near the top to dock it again.
- **Visual Styles**: Auto (black notch docked, glass when floating), Glass everywhere, or Black everywhere, with an adjustable glass tint.
- **Apple-Style Shapes**: The island is drawn as one vector outline with true continuous corners (not rounded rectangles), including the notch's ears, and content blurs and scales as it changes.
- **One Design System**: A single type scale (Inter), icon family, spacing grid and control set across every view, with color reserved for meaning.
- **Hover to Open**: Rest the pointer on the notch and the panel opens; move away and it closes (click-to-open is one setting away).
- **Real App Icons**: Notifications show the sending app's icon.
- **Gestures**: Scroll over the island to change volume (with an on-island volume HUD), scroll sideways to skip tracks, swipe a notification up to dismiss it.
- **Spring Physics**: Morphs follow your Animation Intensity, from calm to bouncy, and the island squishes when pressed.
- **Focused Home**: Open the notch and you get just the player (or a large clock when nothing plays) and one calm line: the time, weather, and your next calendar event or task. Everything else is one tab away.
- **Tasks**: A simple to-do list. Type, press Enter, tick it off. Stored only on this PC; the next open task shows on Home.
- **Timer & Stopwatch**: Type any duration into the big readout or tap a preset; it counts down live in the notch and chimes when done.
- **File Shelf**: Drag files onto the notch to park them, then drag them out into any app later.
- **Clipboard History**: Recent copied text and images, one click to copy again. In memory only; content apps mark as private (passwords) is never kept.
- **Control Center**: Wi-Fi and Bluetooth toggles, a list of nearby Wi-Fi networks to join (with an inline password prompt), paired Bluetooth devices, volume and brightness sliders, battery and Focus status.
- **System Live Activities**: Volume and brightness HUDs for the hardware keys, charging and low-battery alerts, Bluetooth devices connecting, Focus turning on or off, and Mac-style green/orange dots while the camera or microphone is in use.
- **Synced Lyrics (opt-in)**: The current lyric line under the playing track, from LRCLIB.
- **Persistent User Preferences**: Local persistence for transparency, pill length, orb size, idle behavior, and privacy toggles.
- **Tray Icon & Global Hotkey**: Open the island from the tray or with `Ctrl+Alt+Space` (falls back to `Alt+Shift+Space` or `Ctrl+Alt+I` if another app owns it).
- **Launch at Startup**: Optional, from Settings or the tray menu.
- **Remembered Position**: FLOAT remembers where you left it, docked or floating.
- **Multi-Monitor & DPI Aware**: Crisp rendering across standard and high-DPI Windows display scaling.
- **Packaged AppModel Identity**: MSIX package architecture with native Windows restricted capabilities.

---

## 🔄 How FLOAT Works

```text
[ Normal Flow ]
Compact Pill ────────( ~3s untouched )───────► Ambient Orb (48×48)
     ▲                                                │
     └──────────────( hover / double-tap )────────────┘

[ Notification Flow ]
Active State (Media / Pill / Orb)
     │
     ▼ (Windows toast arrives)
Temporary Preview Banner (~3.5s)
     │   (media keeps playing in a split bubble beside the pill)
     │
     ▼ (3.5s dwell expires)
Exact Previous State Restored (Media / Pill / Orb)
     └─► Notification remains saved in Notification Section

[ Media Flow ]
Media Stream Detected ──► Media Pill (Album Art + Marquee Title + Equalizer)

[ Expanded Surface Flow ]
Pill / Orb ──( Click )──► Expanded Surface [ Media | Notifications | Settings ]
```

---

## 🖼️ Screenshots

All screenshots use demo content.

### The island

![The pill while music plays](assets/screenshots/pill-media.png)

![Home: the player, the time and your next task](assets/screenshots/panel-home.png)

### Search and Paste

![Search: apps, files, settings and quick sums](assets/screenshots/search.png)

![Paste from clipboard history or a pinned snippet](assets/screenshots/paste.png)

### Tasks, Focus and Controls

![Tasks](assets/screenshots/panel-tasks.png)

![Focus Sessions](assets/screenshots/panel-focus.png)

![Controls: Wi-Fi, Bluetooth, volume, brightness and battery](assets/screenshots/panel-controls.png)

### Settings

![The Settings window](assets/screenshots/settings.png)

![What's new, shown once after an update](assets/screenshots/whats-new.png)

### Floating glass

![Dragged off the edge, FLOAT becomes a glass pill](assets/screenshots/glass-pill.png)

![The panel in glass](assets/screenshots/glass-panel.png)

---

## 🎮 Controls & Gestures

| Gesture / Action | Target | Result |
| :--- | :--- | :--- |
| **Single Click** | Compact Pill | Opens Expanded Surface |
| **Single Click** | Orb | Opens Quick Actions or Notification Preview |
| **Double Click** | Compact Pill | Morphs to Orb |
| **Scroll** | Island | Changes system volume and shows the volume HUD |
| **Scroll sideways / Shift+Scroll** | Island | Previous / next track |
| **Swipe up** | Notification | Dismisses it |
| **Double Click** | Orb | Morphs to Compact Pill |
| **Hover (200ms dwell)** | Compact Pill | Expands to Compact Preview |
| **Hover** | Orb | Wakes up and morphs to Compact Pill |
| **Pointer Leave** | Compact Preview | Returns to Compact Pill (160ms delay) |
| **Click** | Split Bubble | Opens Expanded Surface |
| **Click outside** | Expanded Surface | Collapses back to resting mode |
| **Drag** | Island | Repositions FLOAT; drops near top-center snap back to it |
| **Escape Key** | Expanded Surface / Preview | Closes surface / preview and returns to resting mode |
| **`Ctrl+Alt+Space`** | Anywhere | Toggles the Expanded Surface (see Settings for the active hotkey) |
| **Left-click** | Tray icon | Opens the Expanded Surface |

---

## 🚀 Installation

### For Users

Download from the [Releases](https://github.com/Sahaj1207/FLOAT/releases/latest) page:

- **Setup program (recommended)**: run `FLOAT_<version>_x64-setup.exe`.
- **MSIX package**: `FLOAT.msix` needs FLOAT's certificate trusted once before it will install on a new PC.

> **"Windows protected your PC"?** FLOAT isn't signed with a paid certificate yet, so Windows doesn't recognise it. Click **More info → Run anyway**. The installer is built from the code in this repository, and GitHub shows each file's SHA-256 checksum so you can check your download.

Step-by-step instructions for both are in [docs/INSTALL.md](docs/INSTALL.md).

### For Developers

Clone the repository and build from source:

```bash
git clone https://github.com/Sahaj1207/FLOAT.git
cd FLOAT
```

---

## ⚡ Quick Start

### Prerequisites

- **Windows**: Windows 10 (Build 17763 / Version 1809+) or Windows 11
- **Node.js**: v18.0 or higher (v20+ recommended)
- **Rust**: 1.75.0 or higher (`cargo`, `rustc`)
- **Tauri Prerequisites**: C++ Build Tools for Visual Studio 2022
- **WebView2 Runtime**: Pre-installed on Windows 11 and modern Windows 10

### Development Mode

```powershell
# Install dependencies
npm install

# Start Vite dev server + Tauri desktop window
npm run tauri dev
```

### MSIX Release Packaging

To compile the production bundle, build the Rust binary with custom protocol, generate the AppxManifest, pack the MSIX, sign it with a developer certificate, and install it locally:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\package-msix.ps1
```

---

## 🔐 Privacy

- **Local Processing**: All media and notification data is processed locally on your machine using standard Windows WinRT and GSMTC APIs.
- **No Cloud Account**: FLOAT does not require external user accounts, cloud servers, or API keys for its core functionality.
- **Privacy Mode**: You can disable notification content previews in the Settings tab to hide message titles and bodies while retaining presence dots.
- **Network Use**: Once a day FLOAT asks GitHub for the latest version number (turn it off in Settings › Updates). Apart from that, only three opt-in features talk to the internet, and all are off until you set them up: **Synced Lyrics** sends the playing track's title, artist, album and length to [lrclib.net](https://lrclib.net); **Weather** sends the city name you type to [open-meteo.com](https://open-meteo.com); **Calendar** downloads the private ICS link you paste.
- **Wi-Fi passwords** you type to join a network go straight to Windows, which stores the profile; FLOAT keeps nothing.
- **Clipboard History** stays in memory and is never written to disk. Content that apps flag as private (password managers) is skipped, and turning the feature off clears it.
- **File Shelf** stores only file paths, in your app data folder; files are never copied or uploaded.

---

## 🛠️ Tech Stack

- **Desktop Framework**: [Tauri 2.0](https://tauri.app/)
- **Backend**: [Rust](https://www.rust-lang.org/) (WinRT, `windows-rs`, `win-gsmtc`, `tokio`, `serde`)
- **Frontend**: [React 19](https://react.dev/), [TypeScript](https://www.typescriptlang.org/)
- **Build Tool**: [Vite](https://vitejs.dev/)
- **Animation Engine**: [Framer Motion](https://www.framer.com/motion/)
- **Webview**: Microsoft Edge WebView2
- **Packaging**: Windows MSIX / AppModel Identity

---

## 📂 Project Structure

```text
FLOAT/
├── assets/                 # Brand icon and README screenshots
├── docs/                   # INSTALL, USER_GUIDE and DEVELOPMENT guides
├── promo/                  # The launch film (HTML, voice, render scripts)
├── scripts/                # package-msix.ps1: build, sign and pack the MSIX
├── src/                    # React 19 front end
│   ├── activities/         # Tasks, notes, snippets, focus and timer stores
│   ├── components/float/   # The island, its panel views, Search, Quick Look
│   ├── components/textgrab # Copy Text from Anything overlay
│   ├── island/             # Island geometry
│   ├── motion/             # Apple-style springs (duration + bounce)
│   ├── platform/           # Typed bindings to the Rust commands
│   ├── search/             # Quick answers: sums and unit conversions
│   ├── services/           # Settings persistence and theming
│   └── settings/           # The Settings window
└── src-tauri/              # Rust back end (Tauri 2)
    └── src/
        ├── lib.rs          # Setup, command registration, events
        ├── window.rs       # The click-through island window
        ├── backdrop.rs     # Native glass (Windows compositor)
        ├── media.rs        # Now Playing via GSMTC; visualizer.rs: WASAPI loopback
        ├── notifications.rs# Windows notification listener
        ├── search.rs       # Apps, files, Settings; Windows Search index; Quick Look
        └── ...             # clipboard, shelf, hotkeys, volume, brightness,
                            # connectivity, calendar, weather, updater, and more
```

---

## 📦 Project Status

**FLOAT v3.3.0** is the latest release: timers and notes from [TIDE](https://github.com/Sahaj1207/TIDE), on top of 3.2's Mac glass (frosted, light-bending glass with a clear-to-frosted slider), Apple's corners and motion throughout, and search inside documents with Quick Look, on top of 3.1's time on the idle island and new icon, and 3.0, which added a Settings window, data backups with export and import, What's new after updates and Copy diagnostics, on top of 2.3's Clipboard superpowers, mic mute, earbud battery, Quick Notes and commands in search, 2.2's Focus Sessions, the meeting countdown and Copy Text from Anything, and 2.1's search, island shape, downloads and calls, mouse and touch settings, and in-app updates (Settings › Updates). Install the MSIX for the full experience: launch at startup, instant notifications and Wi-Fi/Bluetooth toggles need the packaged app.

Glass needs Windows 11; on Windows 10 the island falls back to a solid tint.

---

## 📄 License

Distributed under the [MIT License](LICENSE).