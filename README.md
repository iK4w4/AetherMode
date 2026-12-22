<p align="center">
  <img src="assets/icon.png" width="120" alt="AetherMode icon">
</p>

<h1 align="center">AetherMode</h1>

<p align="center">One switch for the whole machine: <strong>Maximum</strong> for plugged-in performance, <strong>Efficient</strong> for battery or a quiet desktop.</p>

<p align="center">
  <a href="https://github.com/iK4w4/AetherMode/releases"><img src="https://img.shields.io/github/v/release/iK4w4/AetherMode" alt="Release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-blue" alt="Platform">
  <img src="https://img.shields.io/badge/Rust-pure-orange" alt="Pure Rust">
  <img src="https://img.shields.io/badge/size-6.5%20MB-blue" alt="Size">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-green" alt="License"></a>
  <a href="https://github.com/iK4w4/AetherMode/actions/workflows/ci.yml"><img src="https://github.com/iK4w4/AetherMode/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<p align="center">
  <a href="https://t.me/iK4w4"><img src="https://img.shields.io/badge/Telegram-channel-2CA5E0" alt="Telegram channel"></a>
  <a href="https://t.me/AskKawaBot"><img src="https://img.shields.io/badge/Telegram-%40AskKawaBot-2CA5E0" alt="Support bot"></a>
</p>

Pure Rust, native UI, one portable exe, no telemetry. The only network use is the optional update check below. **Standalone: it calls no other app or tool and needs nothing else installed** — no runtimes, no vendor software, no helpers. Everything is done through Windows' own APIs. Works on any laptop, desktop or handheld, any brand. Dark and light themes, with a translucent glass backdrop when Windows provides it and the same layout in opaque colours when it does not.

## Screenshots

<p align="center">
  <img src="screenshots/dashboard-dark.png" width="100%" alt="Dashboard, dark theme">
</p>

<p align="center">
  <img src="screenshots/scan-dark.png" width="49%" alt="Machine scan, dark theme">
  <img src="screenshots/settings-dark.png" width="49%" alt="Settings, dark theme">
</p>

<p align="center">
  <img src="screenshots/diagnostics-dark.png" width="49%" alt="Diagnostics, dark theme">
  <img src="screenshots/dashboard-light.png" width="49%" alt="Dashboard, light theme">
</p>

## Download

Grab `AetherMode.exe` from the [releases page](https://github.com/iK4w4/AetherMode/releases) and run it. Windows 10 or 11, 64-bit, brand-new install included: nothing else to install, no account, no leftover config needed. It opens without administrator rights so you can scan first; use the Relaunch as administrator button before applying a mode, because applying is blocked without it. One copy runs at a time.

Config (`AetherMode.toml`) lives beside the exe. Rollback backups and app state live in `%LOCALAPPDATA%\AetherMode\AetherMode-data`, stable across folders and versions, so a new copy always finds the previous copy's backup; backups from older beside-the-exe copies are still read. If `%LOCALAPPDATA%` is unavailable, backups fall back beside the exe.

The exe is not code-signed yet, so Windows SmartScreen may warn on first run: choose **More info**, then **Run anyway**. That warning is about the missing signature, not a detection.

To remove it: roll back from inside the app if you want the previous settings restored, then delete the folder. Nothing is installed anywhere else.

## Features

- **Machine scan** — chassis, CPU cores and hybrid split, GPUs and which one drives the display, memory sticks, channels and speed, system-drive model, bus and capacity, display modes and HDR, battery health and cycles, OS edition and build, BIOS, power plans and installed apps. Every field is read from the machine or shown as Unknown, never guessed.
- **Maximum and Efficient, side by side** — every row is derived from the scan, and skipped rows say why. A desktop has no battery or lid, so those rows are skipped instead of written blindly.
- **Verified apply** — a fresh Balanced-derived plan per mode, every CPU, timer and device value written through the native Windows power API, then read back. Mismatches are self-corrected once, then named honestly in the result.
- **Windows layer** — Power Mode vote (Best Performance / Best Efficiency) with processor settings mirrored into the matching overlay, background apps, power throttling, Game Mode on, Game DVR capture off, hardware GPU scheduling on, browser saver policies for installed Chrome, Brave and Edge, startup apps per mode, and per-app GPU preferences when a discrete GPU exists.
- **Display refresh** — from enumerated panel modes only, on the primary panel, read back after applying.
- **Vendor profiles, honestly manual** — this app calls no other app, so the vendor profile and fan settings are exact manual steps per brand (MSI, ASUS, Lenovo, HP, Dell, Acer, Razer, Gigabyte, Samsung, LG), with fan boost OFF in both modes. No EC registers are written blindly and no profile change is ever faked.
- **Self-diagnosis** — the Diagnostics page and the exported report list proven problems first (scan gaps, config warnings, dead counters, failed steps, readback mismatches, high discharge), each with evidence and the next step. A clean machine says so in one line. The log filters by severity with counts, and the report copies or exports in one click.
- **Backup, rollback and drift check** — a snapshot is taken before every apply, rollback restores it, and the drift check names every value that no longer matches the mode.
- **GitHub auto-update** — checks the latest release at startup (toggle in Settings, check only), shows the release notes in About, and installs only when you click Update: the new exe is downloaded over HTTPS, verified against the release size and SHA-256 digest, swapped in with the old exe kept for rollback, and the app restarts itself.
- **Live dashboard** — own readings only: CPU load, GPU load on a desktop whose GPU already drives the display, battery and discharge on a portable, display refresh, RAM used. Temperature and fan speed have no safe own source without drivers or external tools, so they are not shown or invented. A GPU state without evidence reads Not measured, never Asleep.

## Updates

At startup the app asks GitHub whether a newer release of `iK4w4/AetherMode` exists (Settings → Check for updates, on by default). That is one HTTPS GET of the public release data through Windows' own WinHTTP — no account, no telemetry, nothing about your machine is sent. Offline or no release yet is a quiet log note, never an error popup.

If a newer version exists, About shows it with the release notes. Nothing downloads or installs until you click **Update**. The release's `AetherMode.exe` asset is downloaded, checked against the size and SHA-256 digest GitHub publishes for it, then swapped in: the running exe is renamed to `AetherMode.exe.old`, the new one takes its place, and the app restarts. If anything fails, the original exe is restored and nothing changes. The `.old` file is removed on the next launch. For this to work, each GitHub release must attach the plain `AetherMode.exe` as an asset (a `.7z` alone cannot self-install, and the app says so instead of faking it).

## How it works

Applying a mode takes a backup snapshot first and aborts before changing anything if the snapshot cannot be taken. The snapshot holds the previous plan, every registry value that will be touched, the display rate and the overlay processor values. The overlay mirror exists so the Windows Power Mode overlay cannot fight the plan; because the previous overlay values are in the snapshot, rollback restores them too. Re-applying a mode keeps the original snapshot, so rollback lands on the state before the first apply. If that snapshot is missing or unusable (moved app, deleted backup), the app recovers automatically instead of blocking: it snapshots the current state as the baseline, rolls back to Balanced, and says plainly that the pre-first-apply state cannot be restored from there. Rollback deletes only the exact plan the apply created.

A snapshot file is treated as untrusted data: the mode label, plan GUIDs and every registry key are validated against an allowlist before anything is restored.

Brightness is set through the Windows display driver on the internal panel, with the power-plan brightness value as the fallback. Refresh uses enumerated panel modes only. The only programs ever started are this exe itself (the administrator relaunch and the restart after an update you approved) and, on your click, your browser or file manager for the credit and folder buttons.

## Safety

- Fan boost OFF always, in both modes. Fans follow temperature and load on their automatic curve.
- The discrete GPU is never polled on a portable, so it stays asleep. Windows GPU counters are read only on a desktop whose discrete GPU is already awake and driving the display.
- No services or drivers are disabled. No external app or tool is called, ever. No vendor or EC write is attempted.
- Backup first, verified after, honest result. A failed layer is named in the headline, never hidden.
- No telemetry, no accounts, no upload. Settings stay in `AetherMode.toml` beside the exe; one bad value falls back to its default and unknown keys are kept as written.

## Build

Requires a Rust toolchain on Windows (MSVC or GNU).

```
cargo build --release
```

The exe is written to `target\release\AetherMode.exe`. Tests:

```
cargo test
```

## Author and credits

AetherMode is made by **iK4w4**.

- Telegram: [@AskKawaBot](https://t.me/AskKawaBot)
- GitHub: [iK4w4](https://github.com/iK4w4)

## License

Copyright (c) 2026 iK4w4. AetherMode is free for personal and other noncommercial use under the [PolyForm Noncommercial License 1.0.0](LICENSE), with credit to iK4w4 kept in place. Commercial use is not permitted under that license and needs my written permission first — contact [@AskKawaBot](https://t.me/AskKawaBot) on Telegram. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Bundled font and icon licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
