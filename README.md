<div align="center">

<img src="focus-app-icons/icon-256.png" width="120" alt="Awi Focus Tracker app icon">

# Awi Focus Tracker

**by Awais Qarni (awi)**

[![License: MIT](https://img.shields.io/badge/license-MIT-007ec6)](LICENSE)
[![Rust: stable](https://img.shields.io/badge/rust-stable-e57324)](https://www.rust-lang.org/)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows-0078D4)](#install)
[![Offline-first](https://img.shields.io/badge/offline-first-4c1)](#privacy-and-local-data)

**A lightweight Timer & Focus Session tracker docked directly on the Windows taskbar, with automatic Do Not Disturb and zero-loss away protection.**

Awi Focus Tracker opens directly in **Timer** mode on your taskbar without popup windows, lets you switch to **Focus Session** (Pomodoro + Do Not Disturb) anytime while preserving both states, and automatically saves and pauses your tracked time whenever your laptop sleeps, locks, or restarts.

Windows 10 or 11 · 64-bit · No administrator access required · [GitHub Repository](https://github.com/awaisqarni2/Awi-Fous-Tracker)

</div>

## Install

### Windows Installer (Recommended)

Download and run **`AwiFocusTracker-Setup.exe`** (`dist/AwiFocusTracker-Setup.exe`):

[![Download AwiFocusTracker-Setup.exe](https://img.shields.io/badge/Download-AwiFocusTracker--Setup.exe-E54D2E?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/awaisqarni2/Awi-Fous-Tracker/raw/main/dist/AwiFocusTracker-Setup.exe)

- Installs per-user into `%LOCALAPPDATA%\Programs\AwiFocusTracker` (**no administrator rights required**).
- Optionally enables **Start automatically with Windows**, Start Menu shortcuts, and a Desktop shortcut.
- Includes a clean uninstaller under **Windows Settings → Apps**.

### Portable executable

Download standalone [**`taskbar-focus.exe`**](https://github.com/awaisqarni2/Awi-Fous-Tracker/raw/main/dist/taskbar-focus.exe) (`dist/taskbar-focus.exe`), place it in any folder, and run it.

### Build from source (Cargo)

```powershell
git clone https://github.com/awaisqarni2/Awi-Fous-Tracker.git
cd Awi-Fous-Tracker
cargo install --path .
```

## Quick start

1. Launch **Awi Focus Tracker** from your Desktop or Start Menu shortcut. It docks quietly as a compact capsule in **Timer** mode inside your Windows taskbar plus a progress ring in the notification area, and opens your live **Focus Dashboard** (clicking the shortcut again while running brings the Focus Dashboard right to the front; Windows sign-in auto-start launches silently in the taskbar).
2. **Click the clock** to start, pause, or resume:
   - **Pure white** numbers mean your Timer or Focus session is actively running.
   - **Muted grey** numbers with pause bars mean it is paused or idle.
3. **Click the mode pill** (`Timer` / `Focus`, or `T` / `F` in Small mode) to switch between **Timer** and **Focus Session** anytime. Switching automatically pauses and preserves the previous mode without resetting it until you press **Reset**.
4. **Right-click** the taskbar bar or tray icon for **Bar size** (`Large` / `Small`), **Fit in taskbar**, **Lock position**, **Taskbar side**, **Reset**, **Stop**, **Presets**, and **Settings...**.

Windows 11 may place new notification-area icons behind the **^** arrow. Open the overflow area and drag the Awi Focus Tracker icons onto the taskbar if you want them to remain visible.

## Taskbar bar

![Awi Focus Tracker taskbar pill in Large and Small sizes](docs/images/taskbar-pill.png)

The taskbar-docked capsule stays compact, non-activating (clicking it never steals focus from your active app), and customizable:

- **Bar size:** Choose **Large (default, 178px)** for full labels (`Timer`, `Focus`, `Break`) or **Small (compact, 122px)** (`T`, `F`, `B`) when taskbar space is tight.
- **Fit in taskbar:** Automatically matches your taskbar height and keeps the capsule vertically centered inside it on the **Left** or **Right (near clock)** side.
- **Lock / pin position:** Pins the capsule in place so clicks only toggle, switch mode, or reset without accidentally dragging or resizing it.
- **Inline controls:** Single-click the clock to Start/Pause/Resume, single-click the mode pill to switch Timer/Focus while preserving both, and click **Reset** (`↺`) when active to reset the current mode.

Turn the bar on or off anytime from the tray menu (**Hide taskbar bar** / **Show taskbar bar**) or in **Settings → Taskbar bar**.

## Tray status

The notification-area icons show the current state at a glance:

![Windows notification area with the Awi Focus Tracker progress ring and muted-notifications icon](docs/images/tray-icons.png)

- The **progress ring** is taskbar-ink (white/dark) during a stopwatch Timer, coral-red during focus, green during a break, grey while idle, and faded while paused.
- The **crossed-out bell** appears while notifications are muted. It can be hidden independently in Settings.

## Timer, Focus sessions, and zero-loss protection

Awi Focus Tracker gives you two independent modes in one lightweight app:

1. **Timer (Stopwatch — Default):** Counts up live from `00:00` without muting notifications—ideal for tracking daily work, coding, or meetings.
2. **Focus Session (50/10 Default + Do Not Disturb):** Runs 50-minute focus intervals followed by a 10-minute short break and a 30-minute long break after every 2 focus sessions, optionally muting Windows notifications while you focus. Clicking **Reset** (`↺`) during a break ends the break immediately and returns to Focus ready (`50:00`, idle) until you click to start.

Your tracked work is protected automatically:

- **Today's Focus Dashboard, 7-Day & Monthly Insights:** Active running time from both **Timer** and **Focus** sessions is continuously saved per day into permanent local monthly files (`%APPDATA%\taskbar-focus\history\YYYY-MM.toml`, never in Temp) and pauses automatically whenever the timer pauses, stops, or enters a break. Open the **Dashboard** page in Settings or the standalone **Focus Dashboard** window (**Dashboard...**) to view live Today totals, **7 Days** (each day's focus time, daily average, and weekly total), **Months** (per-month insights and daily activity), and **Storage** (exact disk usage and one-click deletion of old month archives).
- **Pause-and-preserve on mode switch:** Switching from Timer to Focus (or back) pauses your current session and remembers its exact time until you return or press **Reset**.
- **Periodic atomic auto-save:** Running Timer and Focus progress is saved atomically every 5 seconds to `session.toml` (as well as immediately on every pause, mode switch, sleep, lock, and shutdown), so even sudden power loss preserves your tracked time.
- **Auto-pause when away:** When your laptop sleeps, locks (`Win+L`), starts a screensaver, or shuts down/restarts, any running Timer or Focus session pauses automatically without losing time.
- **Auto-start & paused restore:** With **Start automatically with Windows** and **Restore paused sessions on restart** enabled (on by default), Awi Focus Tracker relaunches after a reboot with your saved Timer and Focus progress waiting in a **paused** state until you resume or reset.

## Settings

Double-click the tray icon, or right-click the taskbar bar or tray icon and choose **Settings...**. Search from the top of the window, or open any page:

| Page | What it covers |
| --- | --- |
| Dashboard | Live **Today's total focus time** (`HH:MM:SS`), **7-day** & **Monthly** insights, local storage size, delete old months, and standalone Dashboard window |
| Timer | Startup default mode (`Timer` / `Focus`), presets, and interval lengths |
| Sequence | Pomodoro cycles, strict focus, auto-pause on away, startup, and restart restore |
| Notifications | Tray toasts, a centre overlay, and a screen flash |
| Do Not Disturb | Muting during focus, optionally through short breaks, and muted indicators |
| Sounds | Mute, plus which events play the Windows Asterisk cue |
| Taskbar bar | Visibility, always-on-top, Large/Small size, fit in taskbar, lock position, and dock side |
| Hotkeys | Global shortcuts for Toggle, Skip, Reset, and Switch Mode |

![Awi Focus Tracker Settings window on the Timer page](docs/images/settings-window.png)

Changes apply when you select **Save**. **Save as new preset** keeps the current timer lengths as a separate preset. **Restore defaults** loads the built-in values without overwriting your file until you save.

## When a session ends

Each completed focus or break can use any combination of:

- a **tray toast** in the notification area
- a **centre overlay** on the active monitor, with an optional wait-for-dismiss that pauses the timer until you continue
- a **screen flash** that pulses on every connected monitor

Overlay and flash stay visible while Do Not Disturb is on. Toasts wait until muting lifts, so Windows can actually show them.

Sounds are separate: the Windows Asterisk cue from your sound scheme, with a master mute and a switch per event.

## Do Not Disturb

When a Focus session begins, Awi Focus Tracker enables the same **Do not disturb** mode used by Windows. When a break begins, it restores notifications. You can keep muting through short breaks and only unmute on a long break. Windows priority apps and contacts continue to follow your existing priority settings. **Timer** mode never mutes notifications.

## Presets

Awi Focus Tracker includes four built-in Focus presets (**Focus 50/10** is the default):

| Preset | Focus | Short break | Long break | Long break after |
| --- | ---: | ---: | ---: | ---: |
| **Focus 50/10** *(default)* | 50 minutes | 10 minutes | 30 minutes | 2 sessions |
| Pomodoro 25/5 | 25 minutes | 5 minutes | 15 minutes | 4 sessions |
| Deep Work 90/15 | 90 minutes | 15 minutes | 30 minutes | 2 sessions |
| Short 15/3 | 15 minutes | 3 minutes | 10 minutes | 4 sessions |

Presets can be edited, duplicated, and selected directly from the context menu.

## Controls and shortcuts

| Action | Mouse | Default shortcut |
| --- | --- | --- |
| Start, pause, or resume | Left-click the clock or tray icon | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F</kbd> |
| Skip to the next interval | Menu → **Skip to next** | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>B</kbd> |
| Reset current Timer or Focus | Click **Reset** (`↺`) on the bar | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>R</kbd> |
| Switch Timer / Focus mode | Click the mode pill (`Timer` / `Focus`) | <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>M</kbd> |
| Open Settings | Double-click the tray icon | — |
| Open all actions | Right-click the taskbar bar or tray icon | — |

Global shortcuts work from any application and can be changed or disabled in Settings.

## Command-line control

Commands are forwarded to the running application, so scripts and shortcuts do not create a second instance:

```powershell
taskbar-focus --dashboard
taskbar-focus --timer
taskbar-focus --start
taskbar-focus --break
taskbar-focus --mode timer
taskbar-focus --mode focus
taskbar-focus --toggle
taskbar-focus --reset
taskbar-focus --skip
taskbar-focus --stop
taskbar-focus --preset "Deep Work 90/15"
taskbar-focus --quit
```

Run `taskbar-focus --help` for the complete command list, or `taskbar-focus --explain` for a read-only audit of system paths touched.

## Privacy and local data

Awi Focus Tracker does not require an account, collect telemetry, or make network connections. It never requires administrator rights.

Local files are stored in `%APPDATA%\taskbar-focus`:

- `config.toml` contains settings and presets in plain text.
- `session.toml` stores active and paused Timer/Focus snapshots across restarts.
- `history\YYYY-MM.toml` stores permanent daily focus records grouped by month (never in Temp; old months can be deleted individually from the Dashboard).
- `activity.log` records application activity locally.

When **Start automatically with Windows** is enabled, it writes a single per-user `TaskbarFocus` entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## Uninstall

- **If installed via `AwiFocusTracker-Setup.exe`:** Uninstall from **Windows Settings → Apps → Awi Focus Tracker** (automatically stops the app and removes shortcuts and the startup entry).
- **If using the portable `.exe`:** Delete `taskbar-focus.exe` (and optionally `%APPDATA%\taskbar-focus`). Do Not Disturb is restored when the application exits.

## Author & License

Created by **Awais Qarni (awi)** · [MIT License](LICENSE)
