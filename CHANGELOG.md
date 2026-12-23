# Changelog

## 0.3.0

### Added

- **152 power settings, up from 30** — CPU boost, parking, scheduling, idle states, latency hints, storage, USB, PCIe, Wi-Fi, display, sleep and battery guardrails, each with a smart and safe value per mode and power source, a plain reason shown, and settings a machine does not expose skipped with a reason instead of failing.
- **Settings presets** — Everyday, Desk, Travel, Quiet and Present fill brightness, refresh, timers and saver levels in one click; nothing saves or applies until you save and apply a mode.
- **More you can set** — brightness, sleep and screen timers per power source, Energy Saver levels, low-battery warning level, Efficient idle dim level and live update speed, all bounded so a slider cannot make a mode unsafe.
- **System theme** — System, Dark and Light in the sidebar; System follows the Windows app mode live, title bar included.
- **Keyboard everywhere** — Ctrl+1 to Ctrl+6 pages, Ctrl+Tab cycle, Ctrl+S save, Ctrl+F log find, F5 re-scan, F1 shortcut list, standard slider keys.
- **Three-step guide** — scan, pick a mode, apply and verify, shown until the first verified apply and bringable back from About.
- **Deeper scan and diagnostics** — battery health, runtime and charge estimates, pack temperature, charge care, memory commit, displays in use, uptime, free space, pending restart, and named states for Secure Boot, UAC, firewall, automatic updates, Remote Desktop, TRIM, hibernate, Fast Startup, sleep model, Power Throttling, GPU scheduling and memory integrity, each with evidence and a manual next step, never auto-changed.
- **Help card** — "If something looks wrong" on About and in the README, one symptom and one next step per line.

### Changed

- **Live log reworked** — grouped collapsible sections (Scan, Apply steps, Verify readback, Why each setting, Manual steps), bulk collapsed by default, elapsed time and severity per line, filter and search, compact rows, no sideways scroll.
- **Diagnostics reworked** — problems worst-first with counts, evidence and next step, healthy checks hidden behind a show button, grouped exportable report.
- **Settings and Dashboard aligned** — one slider geometry everywhere, equal preset and file buttons, manual checks on the Dashboard are real actions only, per-setting reasons live behind a show button in the log.
- **GPU load split** — discrete and integrated load shown separately from passive Windows counters that never wake a sleeping discrete GPU.
- **Faster and lighter** — per-frame copying removed from the log, verified table and unsaved check; Windows animation-effects setting is followed.
- **Removal steps** — README now covers rolling back first and the settings and backup folder, so deleting files never leaves a mode behind by surprise.

### Fixed

- **Discrete GPU load counted in game** — GPU load was never read on portables, so a hybrid laptop in game showed no discrete load at all.
- **Rollback backup hardened** — a crafted snapshot can no longer delete arbitrary power plans or write arbitrary registry values on an elevated rollback, and the app's own backup can no longer outgrow its validator.
- **Update installs only a verified release** — exact asset name, GitHub hosts only, SHA-256 digest required and re-verified before install.
- **Absent settings skipped everywhere** — apply, verify, drift and current-mode now agree when a machine does not expose an optional setting.
- **Recovery** — one unreadable saved-state field no longer resets everything, and saves and backups are published atomically so a power cut or overlapping copy cannot corrupt them.
- **Unsaved settings** — visible dot from every page, Ctrl+S saves, closing asks Save, Don't save or Cancel instead of silently discarding.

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
