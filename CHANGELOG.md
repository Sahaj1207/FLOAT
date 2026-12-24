# Changelog

## 3.3.0

- **Works with TIDE.** Timers and notes typed in TIDE's Search land on the island: `timer 10 min tea` counts down here under its own name, and `note call the bank` is added to your notes. Any program or shortcut can do the same with `float.exe --timer 600 "Tea"` and `float.exe --note "Call the bank"` while FLOAT runs.

## 3.2.0

Glass and detail, closer to a Mac than ever.

- **Mac glass.** The glass is now drawn like macOS: FLOAT reads what's behind the island and draws Apple's material from it. Colour comes through rich and deep while text and detail melt away, light bends at the curved edge, and a crisp lit edge faces the light with a fainter glint on the opposite side. Settings › Appearance › Mac glass (on by default). While it shows, FLOAT is left out of screenshots and screen sharing, as Windows requires for this; turn Mac glass off to include it.
- **From clear to frosted.** Settings › Appearance › Glass now runs from see-through glass to a heavy frost that hides everything behind it and keeps the island's text easiest to read, like Apple's Liquid Glass slider.
- **Light and dark glass.** Over bright windows the glass turns light and its text turns dark, as on macOS; it switches back over dark backgrounds.
- **Apple's corners everywhere.** Every corner inside the island and in Settings now uses Apple's continuous curve, or is a true capsule like Apple's buttons and switches. Tiles and buttons sit concentric with the island's corners, with an even margin all round (the open island is a little taller for it).
- **Motion like Apple's.** Content changes blur, scale and fade on Apple's springs; the clock, timers and volume roll their digits. Windows' Animation effects switch works like Reduce Motion.
- **Search inside documents.** Search finds files by the words inside them, from the Windows Search index, and lists apps about six times faster. Ctrl+Y (or the eye on a file) opens a Quick Look preview beside the results.
- **Liquid motion (preview).** Settings › Appearance › Liquid motion: Windows animates the island's shape and glass itself, at your screen's refresh rate, so it stays smooth even when FLOAT is busy.
- **Glass in Battery Saver.** The island switches to its solid style while Battery Saver or Windows' Transparency effects are off, instead of showing black glass.
- **Fixes.** Data files saved by Notepad or PowerShell (with a byte order mark) are read correctly again. Lists fade out under the island's edge instead of showing a scrollbar.

## 3.1.0

- **The time on the island.** Settings › Island › Show the time: when nothing is happening, the island shows the time on its left, or the time and the date taking turns. Off by default; music, timers and alerts take over as usual.
- **FLOAT's own icon.** A new app icon, the black island with music waves on a dusk gradient, in the taskbar, Start, the tray and the installers.
- **Settings menus show every option.** Pop-up menus near the bottom of a section were cut off; they now float above the window and open upward when there's no room below.

## 3.0.0

Ready for everyone: a proper Settings window, your data kept safe, and a lighter, sturdier FLOAT.

- **A new Settings window.** Every option in one place, in the style of macOS System Settings, with a sidebar and search. Open it from Controls, from FLOAT's icon in the taskbar corner, or with `float.exe --settings`.
- **Your data, backed up.** Tasks, notes, snippets, focus history and settings are now saved as files on your PC, with the previous version kept and a daily backup of the last 7 days. Settings › General › Your Data can export everything to one file and import it on another PC. Nothing leaves your PC.
- **Glass, closer to Apple's.** The floating island's glass is clearer and more colourful: Windows' blur gets a saturation boost, the tint is lighter, light catches the top-left and bottom-right corners, and the rim glows softly like the edge of a lens. Settings › Appearance › Glass tint still makes it darker.
- **Move it by its handle.** The open panel moves only by the small bar at its top (drag it with a mouse or a finger; click it to close), so clicking, selecting and scrolling inside the panel never drag the island. Swiping up to close by touch works from the top bar. The pill still moves from anywhere.
- **What's new.** After a feature update the island opens once on what changed. New installs get refreshed welcome tips, including the paste picker and Copy Text.
- **Easier to report problems.** FLOAT keeps a small local error log. Settings › About › Copy diagnostics makes a short report to paste into an email or a GitHub issue. It never includes your notes, tasks, clipboard or calendar, and FLOAT never sends it.
- **Lighter in the background.** Fewer wake-ups while you aren't using the island, so it's easier on your battery.
- **Works on more PCs.** On Windows 10 the island uses its solid style instead of broken glass. Copy Text explains how to add a text-recognition language when Windows has none.
- **Clean installs.** The setup program closes a running FLOAT before updating, and uninstalling removes the start-with-Windows entry while keeping your data.
- **Controls.** Links to Wi-Fi, Bluetooth and Sound settings, and "Wired" when you're on Ethernet.

## 2.3.0

Everyday control, and Clipboard superpowers.

- **Paste from anywhere.** Press Ctrl+Alt+V in any app: the island shows your pinned snippets and clipboard history. Type to filter, then Enter (or 1–9) pastes straight into the app you were in. Ctrl+P pins or unpins.
- **Pinned snippets.** Pin text you paste often (an email address, a signature) and it stays at the top for good, even after a restart. Pin from the paste picker or the pin on any Clipboard tile.
- **Mic mute.** Ctrl+Alt+M mutes or unmutes your microphone; a small red mic sits on the island while it's muted, whichever app muted it.
- **Earbud battery.** A few seconds after earbuds or a headset connect, the island shows their battery. Controls › Bluetooth shows it too.
- **Quick Notes.** A scratchpad beside your tasks (Tasks | Notes): type and it's saved, flip through older notes, copy or delete.
- **Search your own things.** Search now finds your clipboard history, pinned snippets, Tray files, tasks and notes.
- **Commands in search.** Type lock, sleep, restart, shut down, sign out, dark mode, light mode, empty recycle bin or mute mic. Restart, shut down and sign out ask for a second Enter.
- **Check for Updates…** in the FLOAT icon's menu (taskbar corner).

## 2.2.2

- **New version? You'll know.** Once a day FLOAT asks GitHub for the latest version number, and when there's a new one the island shows it with **Update** and **Later**. Update downloads and installs it right there; Later hides it for that version. Turn it off in Settings › Updates › Check Automatically.
- **Calendar link check.** Settings › Widgets › Calendar now says whether your link works ("Connected · next: Standup, Mon 9:00") or why not. Pasting Google's public address for a private calendar explains that you need the "Secret address in iCal format" instead.
- **Smarter "next event".** Like Apple's Up Next, all-day events and long multi-day events (a trip, a course) no longer show as your next event or count down in the island; only real appointments do.

## 2.2.0

Two productivity features, after Apple's Focus and Live Text.

- **Focus Sessions.** Pick a task (or type one), choose 25, 50 or any minutes, and the island becomes that task: a progress ring and countdown that stay with you while you work. When time's up: Done (ticks the task off), +5, or a break (5 min, 10 after a long session). Start from Focus & Timer, the target button on any task, or search ("focus", "focus 50", "focus report 25"). Today's focus time, sessions and streak stay on your PC.
- **Calm notifications while focusing.** FLOAT holds its notification banners and shows a short summary when the session ends, or just the unread dot (Settings › Focus Sessions). Calls always come through.
- **Meeting countdown.** With your calendar linked, the next meeting appears in the island 10 minutes before, counting down, with **Join** for Teams, Zoom, Meet and Webex links. A meeting starting pauses your focus session.
- **Copy Text from Anything.** Press Ctrl+Alt+T (or search "copy text"), drag over any part of the screen, and its text is copied, even from images, videos and screenshots. Recognition runs on your PC with Windows' built-in text recognition. `float.exe --copy-text` starts it too, for your own shortcuts.

## 2.1.2

Inspired by the Dynamic Island on the new MacBook Pro.

- **Search in the island.** Find apps, Settings pages, files and folders, and get instant sums and unit conversions ("15% of 80", "5 km to mi"). Open it with the search icon, Alt+Space (when no other app owns it), or just start typing in the open panel. Everything is searched locally; it learns what you open most.
- **Island shape.** The docked island is now a black pill a few pixels below the top edge, like the new MacBook Pro. The fused notch is still available in Settings › Island Shape.
- **Downloads and Nearby Share.** Finished downloads and received files show in the island with Open and Show in folder.
- **Calls.** Incoming Phone Link calls show as a ringing activity until the call ends.
- **Updates from inside FLOAT.** Settings › Updates › Check for updates. FLOAT only asks GitHub when you press it, downloads the right installer for your copy, checks it against GitHub's published checksum and opens it.
- **Smoother music controls.** Play/pause responds the instant you tap and its icon morphs between the two shapes. Resting the pointer on the island's play button no longer opens the panel, so you can play and pause right from the pill.
- **New waveform.** The three bouncing bars are now a five-bar waveform that follows six frequency bands of what's playing, moves on springs at 60 fps, and settles into dots when paused.
- **Music waves.** Open the island while music plays and soft glowing waves flow along the bottom, tinted by the album art: bass, mids and treble each move one layer. Turn them off in Settings › System › Music Waves.
- **Mouse & Touch settings.** Hover delay, scroll for volume, sideways skip, middle-click play/pause. On touchscreens: tap or flick down to open, flick up to close, hold then drag to move, with larger controls.

## 2.0.0

A ground-up redesign. FLOAT is now a MacBook-style notch for Windows.

### Design
- **The notch.** Solid black, flush with the top edge, drawn as one vector outline with Apple-style continuous corners and the small ears where it meets the screen edge. It grows to fit what is live.
- **Float it.** Drag the notch off the top and it becomes a floating pill; drop it back near the edge to dock it.
- **Real glass.** The floating pill and panel blur what is actually behind them (Windows 11), with a lit rim and gloss. Styles: Auto, Glass, Black, with an adjustable tint.
- **One design system.** One typeface (Inter), one icon family, one spacing and corner scale across every view.
- **Motion.** Springs follow Animation Intensity; content blurs and scales as it changes; the island squishes when pressed.

### The panel
- **Focused Home.** The player (or a large clock) and one line: time, weather, your next event or task.
- **Tray.** Drop files on the notch to park them and drag them out into any app; plus a clipboard history of recent text and images.
- **Tasks.** A simple local to-do list.
- **Timer.** Type any duration or tap a preset; stopwatch included. Counts down live in the notch and chimes when done.
- **Controls.** Wi-Fi and Bluetooth switches, nearby networks to join, paired devices, volume and brightness, battery, Focus status, and CPU / memory / network speed.
- **Hover to open**, a global hotkey, and a tray icon.

### Live in the notch
- An equalizer driven by the actual audio, tinted by the album art.
- Notifications with the sending app's real icon; music moves to a side bubble while one shows.
- Volume and brightness when you use the keys or scroll on the notch; charging and low battery; Bluetooth devices connecting; Focus changes; camera and microphone indicators.
- Synced lyrics, weather and a calendar's next event (each opt-in; these are the only features that use the network).

### Under the hood
- The island lives in one fixed click-through window; morphs never resize it, and the space around it no longer blocks clicks.
- Hides over fullscreen apps, remembers its position, launches at startup, single instance.
- Fixed: media controls could target the wrong app; notifications at startup were lost; notifications never arrived in unpackaged builds; Focus status went stale; Escape did not close the panel.

### Upgrading from 1.x
- Saved appearance settings move to the new defaults once.
- A short welcome explains the new gestures on first launch.

## 1.0.1

- Stabilized the interaction model. See the Git history for details.
