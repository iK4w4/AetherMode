<p align="center">
  <img src="assets/icon.png" width="120" alt="AetherMode icon">
</p>

<h1 align="center">AetherMode</h1>

<p align="center">
  One switch for your whole machine.<br>
  <strong>Maximum</strong> for plugged-in performance. <strong>Efficient</strong> for battery or a quiet desktop.<br>
  One portable exe. No installer, no account, no telemetry.
</p>

<p align="center">
  <a href="https://github.com/iK4w4/AetherMode/releases"><img src="https://img.shields.io/github/v/release/iK4w4/AetherMode" alt="Release"></a>
  <img src="https://img.shields.io/badge/platform-Windows_10_%2F_11-333" alt="Platform">
  <img src="https://img.shields.io/badge/built_with-Rust-007ec6" alt="Built with Rust">
  <img src="https://img.shields.io/badge/download_size-~7.7_MB-brightgreen" alt="Download size">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm_Noncommercial_1.0.0-333" alt="License"></a>
  <a href="https://github.com/iK4w4/AetherMode/actions/workflows/ci.yml"><img src="https://github.com/iK4w4/AetherMode/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="https://t.me/iK4w4"><img src="https://img.shields.io/badge/Telegram-@iK4w4-26A5E4?logo=telegram&logoColor=white" alt="Telegram"></a>
  <a href="https://t.me/AskKawaBot"><img src="https://img.shields.io/badge/Telegram_Bot-@AskKawaBot-26A5E4?logo=telegram&logoColor=white" alt="Telegram Bot"></a>
</p>

![Dashboard, light theme](screenshots/dashboard-light.jpg?v=20261230c)
*Dashboard — Maximum and Efficient mode cards, live load, verified values.*

## Download

Get `AetherMode.exe` from [Releases](https://github.com/iK4w4/AetherMode/releases) and run it.
Windows 10 or 11, 64-bit. Nothing else to install.

It opens without admin rights so you can scan first.
Applying a mode needs admin — use the relaunch button in the app.

Not code-signed yet, so SmartScreen may warn: **More info → Run anyway**.

## Modes

| | Maximum | Efficient |
|---|---|---|
| CPU | Full boost and fast ramp plugged in, bounded and quieter on battery; hardware performance control stays on so every preference takes effect | Full boost plugged in, stronger saving on battery through preference, parking and idle states; never a forced clock or voltage |
| Display | Highest refresh the panel offers, exact chosen brightness, no dimming plugged in, windowed games use the flip model | Chosen brightness per power source, idle dim on battery, video playback saves power |
| Timers | No sleep or screen-off plugged in by default; optional timers in Settings; battery sleep and hibernate timers always bounded | Shorter screen, sleep and hibernate timers, Energy Saver earlier on battery |
| Lid and buttons | Lid does nothing only docked on AC; power and sleep buttons only ever sleep; opening the lid turns the display on | Same safe buttons; lid close sleeps on battery |
| Devices | USB, PCIe, Wi-Fi and storage at full speed plugged in, light saving on battery | Deeper device, link and storage saving on battery, never maximum saving that drops devices |
| Fans | Automatic curve, never forced | Automatic curve, never forced |
| Battery | Low warning at your chosen level (10-30%), reserve warning at 7%, critical hibernate at 5% | Same guardrails; Efficient saves earlier so the ladder is reached later |

Every setting is applied for a reason, shown in the app and the log.
Nothing is turned on or off just because the mode changed.
Rows that do not fit your machine are skipped, with the reason shown.
A desktop has no battery or lid, so those settings are never touched.

## Features

| | |
|---|---|
| **Machine scan** | CPU, GPU, RAM, storage, display, battery, BIOS, power plans and Windows power state, read from the machine itself |
| **First steps** | Three steps until the first verified apply: scan, pick a mode, apply and verify; the guide can be hidden and brought back from About |
| **Verified apply** | Backup first, every value written then read back, mismatches named; exactly one Maximum and one Efficient plan of its own, its duplicates removed and the other plan kept updated; a same-named plan it never recorded is left untouched and named |
| **Rollback** | One click back to the state before the first apply; the Windows Power Mode vote and vendor profile are named in the result as not restored, and overlay values that were absent before cannot be deleted through the power API |
| **Drift check** | Names every value that no longer matches the mode |
| **Diagnostics** | Problems worst first with evidence and the exact next step, counts header, healthy checks collapsed, grouped exportable report; unknown readings stay unknown |
| **Live dashboard** | Mode cards, CPU and GPU load, RAM, refresh rate and battery, real readings only; manual actions only, per-setting reasons behind a button |
| **Auto-update** | Banner when a release is out, installs and reopens only when you click Update now |
| **Live log** | Grouped collapsible sections (Scan, Apply, Verify, Why, Manual) with elapsed times, filter and level chips; detail opens on demand |
| **Keyboard** | F1 lists every shortcut; Ctrl+1 to Ctrl+6 jump to a page, Ctrl+Tab and Ctrl+Shift+Tab cycle pages, Ctrl+S saves settings, Ctrl+F opens the log filter, F5 or Ctrl+R re-scans, Tab and Shift+Tab move between controls, Enter or Space uses the focused button or mode card, Esc closes a dialog or clears the log filter, and focused sliders take arrows, Page Up/Down, Home and End |
| **Theme** | System, Dark or Light; System follows the Windows app mode |
| **Light at idle** | Off the Dashboard there are no sensor polls, only a slow system-theme check; on the Dashboard readings land every second (Normal), every 4 seconds (Low) or never (Paused, with no wake-ups armed), and the graph repaints at 10 fps focused, 2 fps unfocused, and only per reading under Low or reduced motion |
| **About** | Version, credits, safety rules and the manual checks |
| **Browser speed** | Smart browser GPU (discrete in Maximum plugged in, integrated on battery, system default in Efficient plugged in), hardware acceleration on, Maximum keeps tabs awake and background timers unthrottled, Efficient sleeps tabs at your chosen level; restart the browser after switching |
| **Apps on GPU** | Add any exe, pick Smart, Discrete, Integrated or Default; choice writes at once, card shows the adapter it runs on |
| **Standalone** | Calls no other app or tool. Windows APIs only |

## Screenshots

![Dashboard, light theme](screenshots/dashboard-light.jpg?v=20261230c)
*Dashboard — Maximum and Efficient mode cards, live load, verified values.*

![Machine scan, light theme](screenshots/scan-light.jpg?v=20261230c)
*Machine scan — hardware, display and battery found on this laptop.*

![Settings, light theme](screenshots/settings-light.jpg?v=20261230c)
*Settings — presets, display, timers and per-app GPU choices.*

![Diagnostics, light theme](screenshots/diagnostics-light.jpg?v=20261230c)
*Diagnostics — problems found, with a copyable report.*

![Dashboard, light theme, alternate view](screenshots/dashboard-light-alt.jpg?v=20261230c)
*Dashboard again — Light theme. System and Dark are in the sidebar too.*


## Good to know

- Vendor profile and fan settings are exact manual steps per brand, shown in the app. Nothing is faked, no fan boost, ever.
- Browser GPU preference has no AC/DC form in Windows, so Smart resolves it at apply time from the power source: discrete in Maximum plugged in, integrated on battery so the discrete GPU can sleep, and the system default in Efficient plugged in. Re-apply the mode after plugging or unplugging, and restart the browser, to move it.
- **Apps on GPU** (Settings) does the same per app: add an exe and pick Smart, Discrete, Integrated or Default: the choice writes at once, the card shows what Windows holds, and restarting the app moves it (chat apps need a tray quit first). Smart is Discrete only in Maximum plugged in, Integrated on battery and the system default in Efficient plugged in, so pick Discrete to force the discrete GPU in every mode. Launcher and versioned-folder paths (Discord's Update.exe, old app folders) resolve to the newest real exe automatically. The card names the adapter a running app is actually on, and the diagnostic report carries the exact registry value read back, running process paths and that verdict as proof. Some apps choose their own GPU and may ignore the preference; Electron apps launched from here also get the Chromium GPU switch, and hardware acceleration must be on inside the app. On a single-GPU machine there is nothing to choose and nothing is written.
- GPU load counts both adapters from the passive Windows counters Task Manager uses; no vendor tool is queried, so a sleeping discrete GPU stays asleep and shows a dash until a game wakes it.
- No services or drivers are disabled.
- Settings live in `AetherMode.toml` beside the exe, or in `%LOCALAPPDATA%\AetherMode` when that folder is not writable. Rollback backups and app state live in `%LOCALAPPDATA%\AetherMode` so a newer copy in a new folder still finds them.
- Settings presets (Everyday, Desk, Travel, Quiet, Present) fill brightness, refresh, timers, Energy Saver levels, the low-battery warning level and idle dim in one click, with different plugged-in and battery brightness and timers in every preset; lists and switches stay as they are. Tweak a slider and the set reads Custom. Nothing applies until you save and apply a mode.
- Settings is two balanced columns of cards (Preset, Display, Timers, Battery, GPU pinned apps and Files on the left; Browser, Apps on GPU, At a glance, Policies and Startup app lists on the right), every slider label, track and value on one row; at narrow widths the same cards stack in reading order. Hover a label for its full explanation.
- To remove it fully: roll back in the app first if you want the old power settings back (deleting files alone leaves the applied mode in place), close the app, delete the folder with the exe, then delete `%LOCALAPPDATA%\AetherMode` too — paste that path into the File Explorer address bar to open it. Keeping that folder instead keeps your settings and rollback backup for a later copy.

## If something looks wrong

- **Apply is blocked:** use **Relaunch as administrator** on the Dashboard. Scanning needs no admin.
- **A value changed back:** **Check drift** on the Dashboard names it, then apply the mode again.
- **Want the old state back:** **Roll back** on the Dashboard restores the snapshot from before the first apply.
- **A reading says unknown:** the machine did not report it, and unknown is never guessed. Diagnostics says what to check.
- **An update failed:** the old exe is restored. Download the new one from [Releases](https://github.com/iK4w4/AetherMode/releases) instead.
- **Still stuck:** send the app version, your Windows version and the diagnostic report from the Diagnostics page to [@AskKawaBot](https://t.me/AskKawaBot) on Telegram, after removing anything personal.

## Updates

The app checks GitHub for a newer release at startup (toggle in Settings).
A new version is announced with a banner on the Dashboard, a badge on About and rendered release notes.
Nothing downloads until you click **Update now**; Later silences that version's banner.
Download progress shows real megabytes, the new exe is verified against the release SHA-256, swapped in, and the app reopens by itself.
If anything fails, the old exe is restored; if the new exe cannot start, the next launches roll back to it automatically.

## Build

Windows, Rust 1.88 or newer:

```
cargo build --release
cargo test
```

## Author

Made by **iK4w4** — [GitHub](https://github.com/iK4w4) · Support: [@AskKawaBot](https://t.me/AskKawaBot) on Telegram

## License

Copyright (c) 2026 iK4w4.
Free for personal and other noncommercial use under the [PolyForm Noncommercial License 1.0.0](LICENSE), with credit to iK4w4 kept in place.
Commercial use needs written permission first — contact [@AskKawaBot](https://t.me/AskKawaBot).
