# Changelog

## 0.2.0

### Changed

- **Smart and safe modes** — every setting now earns its place: Maximum is full performance plugged in and bounded on battery, Efficient saves where it pays without crippling responsiveness.
- **AC and DC differ** — boost, parking, timers, brightness and device saving follow the power source instead of one blanket value for both.
- **Safety bounds** — a closed lid on battery always sleeps, Energy Saver never runs on AC, and device saving never goes to maximum.
- **Reasons shown** — the plan preview and the apply log say why each setting is applied on this machine.
- **Flat mode cards** — the dashboard is two plain Maximum and Efficient cards with four honest reason lines each, flat stat cards, and no glass, glow or shadows anywhere.

### Fixed

- **No more forced extras** — background apps, hardware GPU scheduling, menu delay and browser saver policies are no longer forced on or off without a power reason; useful startup apps stay on in both modes.
- **Efficient refresh** — a high-refresh panel steps down to a smooth rate instead of dropping straight to 60 Hz.

## 0.1.0

### Added

- **Maximum and Efficient modes** — one switch for plugged-in performance or battery and quiet use, on laptops, desktops and handhelds.
- **Machine scan** — chassis, CPU cores and hybrid split, GPUs and display-driving GPU, memory sticks, channels and speed, system-drive model, bus and capacity, display modes and HDR, battery health and cycles, OS edition and build, BIOS, power plans and installed apps, with Unknown shown where a value cannot be read.
- **Verified apply** — a fresh power plan per mode, every value written through the Windows power API and read back, with mismatches named in the result.
- **Backup and rollback** — the previous plan, registry values, display rate and overlay values are snapshotted before applying and restored by rollback.
- **Drift check** — compares the active plan and registry layer against the mode and names every value that no longer matches.
- **Windows layer** — Power Mode vote with overlay mirroring, background apps, power throttling, Game Mode, Game DVR, hardware GPU scheduling, browser policies for installed browsers, startup apps and per-app GPU preferences.
- **Standalone** — calls no other app or tool and needs nothing else installed; vendor profile and fan settings are exact manual steps per brand, with fan boost OFF in both modes.
- **Self-diagnosis** — proven problems listed with evidence and next step in the app and the diagnostic report; log filters by severity with counts.
- **Brand-new Windows ready** — opens unelevated for scanning, portable beside the exe with a %LOCALAPPDATA% fallback when that folder is not writable.
- **Live dashboard** — own readings only (CPU/GPU load, battery, display, RAM), and the discrete GPU is never polled on a portable.
- **Portable single exe** — pure Rust, native UI, dark and light themes, no telemetry, plain-text config beside the exe and backups in `%LOCALAPPDATA%`.
- **GitHub auto-update** — startup check against the latest release (toggle in Settings, check only), release notes in About, and click-to-install with size and SHA-256 verification, safe exe swap with rollback, and automatic restart.
- **App icon and credits** — the mode-toggle icon in the window, taskbar and About page, with author credit and support links in the app, the diagnostic report and these docs.
