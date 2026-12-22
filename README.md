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
  <img src="https://img.shields.io/badge/download_size-~6.3_MB-brightgreen" alt="Download size">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm_Noncommercial_1.0.0-333" alt="License"></a>
  <a href="https://github.com/iK4w4/AetherMode/actions/workflows/ci.yml"><img src="https://github.com/iK4w4/AetherMode/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="https://t.me/iK4w4"><img src="https://img.shields.io/badge/Telegram-@iK4w4-26A5E4?logo=telegram&logoColor=white" alt="Telegram"></a>
  <a href="https://t.me/AskKawaBot"><img src="https://img.shields.io/badge/Telegram_Bot-@AskKawaBot-26A5E4?logo=telegram&logoColor=white" alt="Telegram Bot"></a>
</p>

![Dashboard](screenshots/dashboard-dark.png)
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
| CPU | Full boost plugged in, bounded on battery | Boost on AC, off on battery, cores park when idle |
| Display | Highest refresh the panel offers | Smooth lower refresh, dimmer on battery |
| Timers | No sleep on AC, safe timers on battery | Sleep and screen-off on |
| Lid | Do nothing only docked on AC | Always sleeps |
| Fans | Automatic curve, never forced | Automatic curve, never forced |

Every setting is applied for a reason, shown in the app and the log.
Nothing is turned on or off just because the mode changed.
Rows that do not fit your machine are skipped, with the reason shown.
A desktop has no battery or lid, so those settings are never touched.

## Features

| | |
|---|---|
| **Machine scan** | CPU, GPU, RAM, storage, display, battery, BIOS, power plans — read from the machine, unknown stays unknown |
| **Verified apply** | Backup first, every value written then read back, mismatches named |
| **Rollback** | One click back to the exact state before the first apply |
| **Drift check** | Names every value that no longer matches the mode |
| **Diagnostics** | Problems found with evidence and the next step, exportable report |
| **Live dashboard** | Mode cards with the reason for each setting, CPU and GPU load, RAM, refresh rate, battery — real readings only |
| **Auto-update** | Checks GitHub at startup, installs only when you click Update |
| **Standalone** | Calls no other app or tool. Windows APIs only |

## Screenshots

![Machine scan](screenshots/scan-dark.png)
*Machine scan.*

![Settings](screenshots/settings-dark.png)
*Settings.*

![Diagnostics](screenshots/diagnostics-dark.png)
*Diagnostics.*

![Dashboard, light theme](screenshots/dashboard-light.png)
*Light theme.*

## Good to know

- Vendor profile and fan settings are exact manual steps per brand, shown in the app. Nothing is faked, no fan boost, ever.
- The discrete GPU is never polled on a laptop, so it stays asleep.
- No services or drivers are disabled.
- Settings live in `AetherMode.toml` beside the exe. Backups live in `%LOCALAPPDATA%\AetherMode`.
- To remove: roll back in the app if you want, then delete the folder.

## Updates

The app checks GitHub for a newer release at startup (toggle in Settings).
Nothing downloads until you click **Update**.
The new exe is verified against the release SHA-256, swapped in, and the app restarts.
If anything fails, the old exe is restored.

## Build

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
