# Changelog

## 0.3.7

### Changed

- **Close dialog says what happens** — closing with unsaved edits while a task runs now states the edits will be saved before closing, and a failed save keeps the app open instead of discarding them silently.
- **Settings glance is current** — the At a glance rows are built after the editing cards in the same frame, so the first edit shows at once without repainting continuously while settings are unsaved.

### Fixed

- **Plan deletion fails closed** — an unreadable active plan blocks every deletion path (apply abort, cap pruning, dedup, rollback, companion cleanup), a padded recorded GUID still matches the active plan, recorded plans are carried into a fresh snapshot instead of orphaning, the recorded-plan cap deletes only recorded eligible plans in recorded batches and aborts rather than untracking one, and a crash during duplicate cleanup can no longer orphan duplicates as unrecorded.
- **Exactly-two counting is honest** — unrecorded or protected same-named plans explain the excess in the headline instead of failing cleanup, and a rollback retarget is validated like a backup target so it can never land on an overlay or malformed plan.
- **Rollback hive gate** — a snapshot GPU pin under another user's hive is refused when either the current or signed-in user is known, and only an unknown signed-in user is never stranded.
- **Registry type preserved** — `REG_EXPAND_SZ` values restore as expandable strings through write, clear, rollback and snapshot, including merged GPU preferences, and malformed UTF-16 registry text is refused instead of decoding lossily.
- **Config home pinned** — an existing beside-exe config stays the config home even when its folder is unwritable, instead of silently switching to the per-user copy.
- **Storage bus labels** — bus 8 reads RAID and bus 16 reads Storage Spaces.
- **Edge Maximum sleeping tabs** — Maximum disables sleeping tabs on both Edge generations instead of leaving them on.
- **Update swap guarded** — the rollback marker is armed before the exe swap and a marker failure aborts before swapping, a colliding pre-existing staging file is never deleted, a failed relaunch falls through to running instead of exiting silently, reopen is blocked only while an update is actually ready or restarting and never while an app restart is running, and a failed restore of the original exe is reported by type instead of guessed from message text.
- **Verify and drift honesty** — an optional row that becomes unreadable after rewrite counts as a mismatch, drift follows the recorded plan identity over a renamed plan, a failed or panicked apply retires the saved Verified claim, and a read-only scan or drift panic reports that nothing changed instead of looping respawns.
- **GPU verdict and Smart choice** — a hung GPU verdict worker times out and clears stale verdicts in normal use, Smart resolves from the current mode and a fresh plugged-in/battery reading, app add/choice/remove log any validation corrections, and a background app restart gates the GPU card controls.
- **Sensor retry cap** — hung sensor polls stop auto-retrying after five timeouts and only a manual Re-scan re-arms them, not an automatic re-detect after apply or rollback.
- **Config save cannot truncate** — a serialization failure aborts the save instead of overwriting the config with a header-only file, and a malformed legacy vendor key no longer shadows the valid one.
- **GPU load after a gap** — counter collection after a gap over five seconds re-primes instead of showing a historical average as live load.

## 0.3.6

### Changed

- **Settings presets differ on AC and DC** — every preset now fills different plugged-in and battery brightness and sleep/screen timers in both modes (Desk Efficient plugged-in timers are the longer pair its summary promises, Quiet Maximum battery timers no longer repeat the plugged-in pair), and every preset validates clean with no warnings and matches itself exactly.
- **Quadratic scans removed** — snapshot duplicate checks, verify-table row superseding and release-notes link parsing use hash lookups or stop rescanning, so a large preserved snapshot, a 2,000-line verify section or notes full of unclosed brackets no longer slow down with the square of their size.

### Fixed

- **Snapshot GUID whitespace** — a created-plan GUID naming Balanced, High performance or a power-mode overlay with spaces or tabs around it is rejected instead of passing the protected check and deleting a built-in plan on rollback; the previous plan cannot be an overlay, the created list is capped and duplicate-free, and a GPU pin under a system or service SID is not restorable.
- **Power plan enumeration fails closed** — an incomplete plan list (enumeration error, short or zero GUID, unreadable plan name, same GUID under two names, or the plan cap) is treated as unknown, so dedup, rollback and exactly-two counting never decide on a partial list; exact duplicate entries collapse to one, recovery skips overlays and zero GUIDs and never prefers a mode-renamed Balanced, and one GUID carrying both mode names counts as one plan so the other mode is created.
- **Setting clamps at the power table** — brightness, sleep and screen timers, Energy Saver levels, the low-battery warning and idle dim are clamped where the mode values are built, so even a raw unvalidated config cannot make battery standby or screen-off never happen, overflow a timer, or push a percent outside its safe range.
- **Unknown GPU choices resolve safely** — an out-of-range per-app choice reads as Default and an out-of-range browser choice as Integrated, never as Smart pinning the discrete GPU; spaced and duplicated `GpuPreference` tokens parse, a merged value never writes above 2, the signed-in user's hive is still written when the current SID is unreadable, service-account SIDs are rejected and warned about instead of targeted, a Default write reading back absent with sibling tokens intact counts as landed, and the signed-in hive's absent preference wins over the admin hive's copy.
- **Registry values decode exactly or not at all** — short or long DWORD/QWORD data, odd-length UTF-16 strings and value types that cannot be represented exactly are refused instead of padded, truncated or restored as a different type; exactly one NUL terminator is stripped so embedded trailing NULs and interior empty multi-string entries survive, a NUL inside a key or value name is refused before it can truncate the target, and DirectX rollback restores only the flag this app set, preserving sibling flags changed since apply.
- **GPU load counter reads are bounded** — passive PDH counter arrays cap their size, retry a bounded number of times when instances appear mid-read, fail the whole read when the reported count cannot fit the buffer, and skip names that point outside the buffer or lack a terminator inside it, so a malformed sample reads as unknown instead of a wrong adapter split and a sleeping discrete GPU is still never woken.
- **Update cannot downgrade or wander** — the installer itself refuses a same or older version and a non-hex SHA-256 digest before any download, pre-release, space-padded and double-`v` tags are rejected with real semver pre-release ordering, redirects stay bound to their origin and release tag (the API check cannot wander to the CDN, the asset download cannot wander to the API or another tag, and fragment, backslash or control characters in a redirect are refused), an oversized or garbled pending-update marker still rolls back, the stale-file sweep never deletes through a planted staging symlink, and a usable duplicate exe asset is picked over an unusable one.
- **Release notes render honestly** — bidi and control characters are stripped before rendering, the notes cap backs up to a whole line instead of slicing a bold marker in half, and blank lines, numbered lists, task items and quoted lines parse as their own blocks instead of gluing onto the bullet above.
- **Discovery and config spelling** — an empty environment folder no longer turns a candidate path root-relative, wildcard app folders match case-insensitively like Windows and pick the newest version, a 0 Hz display entry is never chosen as a refresh rate, the same GPU app written with forward slashes or doubled separators deduplicates to one canonical entry, only `.exe` paths pass the app gate, and each distinct broken GPU-originals file is preserved once instead of piling up a copy per load or losing the second broken copy.
- **Narrow window with large text** — the Live log filter and level chips stack instead of painting past the right edge, the not-administrator warning and relaunch button stack instead of cutting off, the unsaved-changes bar puts its buttons under the label instead of over it, a long toast stays inside the window, the verified strip line elides inside its strip, a long Apply step label elides inside the button instead of being cut at both ends, and a dialog taller than the screen scrolls its body so its buttons stay reachable.
- **Screen reader names and states** — the GitHub and Telegram icon buttons, the log filter, the Follow switch and progress bars have names; theme, segmented settings, presets, per-app GPU choices and log level chips report which choice is selected; log section headers report expanded or collapsed with their line and problem counts; sidebar badges for unsaved changes and a waiting update are in the page name, not only the hover tooltip; header and status chips read as labels.
- **Preservation copies never overwrite** — a broken config, state or GPU-originals backup is created exclusively and a dangling symlink at its name counts as taken, so the copy can no longer truncate an earlier backup or land through a planted link onto another file, and a second large broken file with the same size but different bytes is preserved too instead of counting as already kept.
- **Recorded plan GUIDs deduplicate by identity** — a legacy uppercase recording and the lowercase form of the same created plan no longer both enter the backup snapshot and invalidate it at rewrite time.
- **Drift outcome always lands** — a drift check whose only problem is the DirectX global value or an unidentifiable signed-in user now reports Drift found and toasts it, instead of producing neither outcome.
- **GPU clear honesty** — clearing an app preference where Windows registry access is unavailable refuses and keeps the captured original, instead of dropping the capture and reporting success.
- **Update digest and staging cleanup** — an uppercase SHA-256 digest that passes the pre-download gate also passes verification instead of failing after the whole download, and a staged exe left by a cross-volume install copy is removed at once instead of waiting for the stale sweep.
- **Verify toggle screen reader name** — the Show all / Show fewer button under the verified table has an accessible name and scrolls into view on keyboard focus, like every other button.

## 0.3.5

### Changed

- **Settings GPU card cost** — app running state, preference readback and file checks refresh at most every two seconds per app instead of enumerating every process on every frame.
- **Process enumeration cost** — the running-app check prefilters plain paths on the snapshot exe name and computes its match keys once, so it opens only same-named processes instead of every process on the machine, and diagnostics no longer reopen matched processes to reread their paths; update hashing no longer copies the whole download to append padding.
- **Reduced motion spinner** — busy spinners stay still and request no repaint when Windows animations are off.

### Fixed

- **Plan identity** — a same-named plan this app never recorded is never overwritten, deleted or claimed as a keeper; it is left untouched and named, and a duplicate whose deletion failed stays tracked so rollback retries it.
- **GPU preference hives** — an unknown signed-in user is warned instead of silent success, the global DirectX flag reaches the signed-in user's hive, unknown hive names fail closed, and clearing an app reports leftovers instead of claiming success.
- **Snapshot and config salvage** — a pre-existing registry value of the wrong type no longer blocks apply, UNC app paths keep their server share, unusable paired settings derive from their partner, and GPU preference clamps are named.
- **Honest state** — verify failures log as errors, rollback and drift clear the green Verified claim, Reset backs up unsaved edits, GPU remove reports save failure, launch works with GPU policies off, and edits are gated while an update installs.
- **Update trust** — the asset URL must name this repository's exact release, staged files are cleaned on every install failure, a failed attempt-marker write rolls back instead of retrying forever, and confirmation waits for the second frame.
- **Alignment** — Scan and About two-column rows fill their width exactly instead of painting 8 px past the edge, and page cards end on the same right edge as the header instead of 16 px short of it.
- **Keyboard and screen readers** — dialog focus can no longer escape behind the modal, Tab focus scrolls into view, the focus ring stays visible on accent-filled controls, shortcuts no longer fire while typing, text size multiplies Windows display scaling instead of cancelling it, and controls expose names, roles and states to screen readers through AccessKit.
- **Safety and recovery** — a pre-activation abort never tells you to roll back over the working mode, applied-and-verified requires the mode plan still active at the end, rollback proves its backup was consumed, GPU sibling tokens changed after apply survive snapshot, clear and rollback, preservation copies are flushed to disk, invalid-text config and state heal with a backup instead of dead-ending every save, and huge config lists deduplicate in linear time.
- **Danger button contrast** — filled danger buttons are opaque in every state, so their white label keeps WCAG AA contrast on hover and press.
- **Close, sensor and worker honesty** — closing is refused while an update installs or reopens instead of exiting mid-swap, hung sensor polls back off 30, 60 then 120 seconds instead of spawning a new thread every 10 seconds, and a background or update task that ends without answering is reported and stays retryable instead of leaving the window busy or silent.
- **Slider keys and list-editor focus** — Ctrl/Alt+arrows no longer step a focused slider, and the Settings list editors show a focus ring while typing.
- **Rollback consumption order** — the backup snapshot is removed before its pointer and GPU preference originals clear only after consumption is proven, so a locked snapshot stays reachable for the retry instead of stranding unreachable, cleanup failures after consumption warn instead of claiming a kept backup, and the running-app name prefilter applies only to plain paths so Squirrel version-folder apps are never missed.

## 0.3.4

### Changed

- **One right edge everywhere** — the scrollbar now allocates exactly the reserved gutter, so cards, header chips, status, log rows, diagnostics and release notes all end on the same line instead of drifting by up to 9 px per tab.
- **Focus ring inside the control** — the keyboard focus outline paints inside the exact control instead of 2 px outside it into card padding.

### Fixed

- **Busy Apply label clipped** — a long apply step label can no longer paint past the Apply button edges.
- **Diagnostics counts wrap** — the error, warning, info and healthy chips wrap to a second row at narrow widths and large text instead of clipping.
- **Clean test data** — a personal username in a test fixture is replaced with a generic one.

## 0.3.3

### Fixed

- **Release notes wrap** — update notes in About wrap inside their box at every window width, bullets hang under their text, the first line is never half-cut, and long words break instead of painting past the card edge.
- **Settings warnings wrap** — a long warning in Settings, the vendor notice on the Dashboard and the guide sentence all wrap inside their own column instead of running under the next control or past the card.
- **Log and diagnostics rows** — wrapped lines are measured with the real font at the exact painted width, rows end before the scrollbar gutter, and a long section summary elides instead of painting over its counts.
- **Tile values stay inside** — a long hardware or gauge value shrinks, then elides at the floor size, a long tile detail grows its row instead of being cut at two lines, and fixed-width buttons and chips elide inside themselves instead of painting past their edges.
- **Apps on GPU row alignment** — the app name, path and Remove button fill the card width exactly instead of running 4 px past its edge.
- **Audit hardening** — a crafted snapshot hive can no longer panic validation, overlay schemes cannot be named as created plans, corrupt GPU-originals are capped and preserved before any save, non-text GPU preferences are never overwritten, clearing an app preserves a newer manual preference, temp cleanup only removes this app's own temps, long registry value names enumerate fully, and an empty display-mode buffer is never handed to Windows.
- **Update pre-check** — a missing digest or implausible asset size fails before any download bytes move, and automatic redirects must be provably disabled or the update request stops.
- **Caption and table wrap** — the low-battery Apply caption wraps inside the window, verified Intended and Actual columns are wider, log timestamps fit after an hour, list editors scroll inside a fixed height, About safety rules balance 3 and 3, and Low live speed repaints at its cadence instead of 10 fps.
- **Notices and build floor** — egui default-font licenses are named, update artifacts are gitignored, the Rust 1.88 floor is declared, and CI builds with the locked dependency set.

## 0.3.2

### Added

- **Browser GPU choice** — Smart (discrete GPU in Maximum plugged in, integrated on battery, system default in Efficient plugged in), Discrete in Maximum, or Integrated always, in Settings; resolved at apply time from the power source, restart the browser to move it.
- **Browser hardware acceleration** — on in both modes by policy so rendering never falls back to software CPU work, with a Settings switch that returns the choice to the browser for a driver that breaks with it.
- **Efficient memory saver level** — Moderate, Balanced (default) or Maximum savings in Settings, instead of always the maximum-savings level that inactivates tabs soonest.
- **Apps on GPU** — add any app exe in Settings (picker or drag onto the window), see its real icon, and pick Smart, Discrete, Integrated or Default per app; Smart uses the discrete GPU in Maximum plugged in and integrated on battery, Launch and Restart buttons make the restart Windows needs one click, and a missing exe is named instead of written blind.

### Changed

- **Per-frame waste removed** — Dashboard, Scan and Settings borrow the machine scan instead of cloning it (and the whole apply report) every frame, font family names are cached instead of allocated per text call, settings warnings are cached until a value changes, shortcut help is static text, and the system-theme check no longer wakes a minimized window.
- **Settings balanced cards** — two equal columns on one atom grid (Preset, Display, Timers, Battery, GPU pinned apps and Files left; Browser, Apps on GPU, At a glance, Policies and Startup app lists right), slider label, track and value on one row, segmented choices and switches ending on the same right edge, At a glance values wrapping whole instead of truncating, and the same cards stacking in reading order at narrow widths with no clipping.
- **Alignment remake** — Settings columns balance with no dead column (Browser is its own card, At a glance is five compact rows), every tab shares one content right edge, tile grids keep column width on short last rows, card titles and elided text centre on the same optical line, chips cap and elide with a tooltip instead of painting past cards, and the sidebar brand, nav, credit and footer share one icon axis.
- **Browser policies are explicit per mode** — Maximum turns Memory Saver and Battery Saver off and stops intensive background timer throttling instead of removing policies and leaving a user's own saver choices throttling Maximum; Efficient enables them, background mode stays off in both modes.

### Fixed

- **Apps on GPU actually applies** — adding an app or changing its choice writes the Windows preference at once and saves itself instead of waiting for Save plus a full mode apply, the card shows the preference Windows actually holds, and Smart resolving to system default in Efficient plugged in is named with the Discrete fix instead of looking dead.
- **Discord and Squirrel apps follow the real exe** — Update.exe and old app-version folders resolve to the newest program exe on add and on every apply, and a category default for the same program can no longer overwrite the user's explicit choice under a different path spelling.
- **Restart honesty** — launching an already-running app no longer claims it moved GPU, restart closes hidden tray windows too, and chat apps that close to the tray are named with the tray-quit step.
- **Log section memory** — toggled-section state for pruned log lines is dropped with the lines instead of accumulating for the whole session, and the diagnostics problems check no longer waits on a flag that was already cleared.
- **Two-column overflow** — Settings, Scan and About columns no longer run 8 px past the content edge, the close-with-unsaved buttons fill the dialog exactly, and tile detail wraps whole words instead of splitting them.
- **Apps on GPU reaches the right user** — when the app runs as a different admin than the signed-in user, the preference also lands in the signed-in user's hive (the one Windows reads for their apps) instead of only the admin's, sibling per-app tokens like Auto HDR survive every write, and apps launched from here start de-elevated as the signed-in user with Chromium's own GPU switch for Electron apps, since an elevated Chromium launch can lose hardware acceleration entirely.
- **Apps on GPU proof** — the card names the adapter a running app is actually on from passive counters, and the Live log and diagnostic report carry stored and resolved paths, the exact registry value read back per hive, running process paths and the adapter verdict for every added app.
- **Failed apply keeps the working mode** — an apply that fails before the new plan activates now deletes only the plan it created and leaves the current mode, registry layer and backup untouched, instead of rolling back to the pre-first-apply state and deleting both mode plans.
- **Update retry cannot eat its rollback** — if the exe was replaced but the rollback marker write failed, retry only reopens instead of reinstalling over the previous version's rollback copy.
- **Elevation never changes settings home** — when a config exists both beside the exe and in the per-user folder, the per-user copy wins either way, so elevated and unelevated runs load the same settings.
- **Preserved backup cannot outgrow its cap** — the snapshot registry-entry limit now allows preserving-merge accumulation across re-applies instead of eventually rejecting the app's own backup and blocking every apply.
- **Small honesty fixes** — a manual update check during the startup check adopts it and reports, drift and rollback no longer show the previous job's progress percent, a corrupt state file healed from the legacy copy no longer piles a new backup copy every launch, and Roll back availability refreshes the moment apply or rollback finishes.
- **Signed-in user GPU preference is snapshotted too** — when AetherMode runs as a different admin, the preference written into the signed-in user's hive is now in the backup, drift check and rollback exactly like the admin hive, instead of being written with no way back.
- **Sibling GPU tokens never read as drift** — Auto HDR, flip-model and adapter tokens beside the preference are judged separately, and removing an app restores its original value or strips only the preference token instead of deleting the whole entry.
- **GPU original capture cannot lie** — a registry read error or a failed backup save stops the write instead of recording the value as absent, and a value the user changed after AetherMode wrote it becomes the new original instead of a stale capture undoing their change.
- **Apps never launch elevated silently** — launching de-elevates through the signed-in user's token in a way that also works under a different admin, and if that fails nothing launches and the reason is named, instead of an elevated launch that can lose GPU acceleration.
- **Update rollback respects file ownership** — an unmarked `.old` file is never rolled back over the exe, and ghost icon buttons stay bare until hover like the labelled ghost buttons.
- **Browser Battery Saver value** — Efficient writes the current below-threshold value instead of the deprecated value Chrome treats as below-threshold since version 121.

## 0.3.1

### Added

- **Update banner** — a new version is announced on the Dashboard with Update now, What's new and Later, plus a badge on About and a status line, instead of hiding in About.
- **Rendered release notes** — headings, Added/Changed/Fixed sections and bold leads in a compact scroll box, never raw markdown.
- **Download progress** — real megabytes and percent while downloading, then verifying, installing and reopening states.

### Changed

- **Later means later** — dismissing an update silences that version's banner; the About badge stays and a newer version announces again.
- **Diagnostics agree** — the page and the exported report use the same sensor readings, and no sensor warnings are invented before the first reading.

### Fixed

- **Duplicate mode plans** — applying a mode now leaves exactly one AetherMode Maximum and one AetherMode Efficient: extra plans with those names are removed in the same apply, the other mode's plan is kept and updated (or created when missing), the scan warns when duplicates exist, and rollback still lands on a plan that exists.
- **Update reopen** — the updated copy waits for the old window to close instead of landing on an already-running dead end, installs and reopens by itself, and rolls back to the previous exe if the new one cannot start.
- **Scan plan column** — the Efficient column no longer clips its last row on laptops.
- **Drift badge** — drift found after a clean apply now wins the badge instead of a green passed count.
- **Live log rows** — wrapped lines are measured at the real font and geometry, so they no longer overlap; skipped verify rows no longer read as differ.
- **Graph honesty** — a stale sample reads Last, never Now, and the Low-speed line reaches the Now edge.
- **Modal focus** — Tab and arrow keys stay inside dialogs, including the shortcut list.
- **Settings warnings** — list overlaps warn as typed, and Maximum refresh never offers a non-panel rate.
- **Honest labels** — unmeasured GPU, unknown display and missing battery say so instead of inventing a state; overflowing hardware chips show +N.
- **Backup integrity** — a snapshot must pass its own loader before apply writes anything, a renamed mode plan is still recognised by GUID, and a broken backup pointer never falls back to an older legacy baseline.
- **Brightness per source** — the live panel gets the plugged-in and battery levels separately instead of one level overwriting both.
- **State and config recovery** — corrupt state heals instead of piling up copies, unknown fields survive, list settings salvage per entry, and clean settings no longer block Apply when the config file is locked.
- **Discovery honesty** — Edge policies need the Edge exe, not a stale registry version, and a partial Discord update folder no longer hides a working install.
- **Efficient refresh** — 0 means smart up to 120 Hz and an explicit 60 Hz is honored; startup-app copy now matches behavior.
- **Elevation home** — relaunching as administrator keeps the config location the unelevated copy used.
- **Update safety** — Apply, Roll back, drift, elevation, reset and closing now wait while an update runs, closing is refused while it installs, settings edited during the download save before reopening, and a release without an exe asset still reports its version instead of failing the check.
- **Update files** — an unmarked `.old` or `.failed` file is never deleted, a failed restore says so instead of claiming success, marker writes are capped, BOM-tolerant and symlink-safe, and a confirmed update never rolls back.
- **Backup and drift honesty** — an aborted apply keeps its backup for a retry, the recorded-plan rewrite passes the same validation as the first snapshot, drift checks startup apps and GPU preference and treats an unreadable value as drift, a renamed mode plan is recognised and deleted by its recorded GUID, and panels above 480 Hz no longer abort every apply.
- **State, config and single instance** — saving never overwrites a broken state file without a preserved copy, pointer and marker reads are capped and BOM-tolerant, atomic writes use unique create-new temp files a planted symlink cannot redirect, and a failed mutex open no longer starts a second copy.
- **GPU and battery readings** — the hybrid load split is mapped by which adapter drives the display and reads unknown instead of mislabelled when it cannot be, a sleeping discrete GPU is no longer called active from integrated load, battery percent outside 0-100 reads unknown instead of stale or green, rates are plausibility-checked, and dual-battery capacities and rates sum across packs.
- **Dialogs, sliders and reports** — Tab reaches every dialog button in both directions, refresh sliders no longer trap arrow keys at 0 or 24, brightness and refresh warnings compare per power source, unknown UAC/TRIM/hibernate states are never shown healthy, partial memory locators no longer claim an exact channel count, the graph axis covers its left edge, diagnostic copy/export rebuild fresh with unsaved settings labelled and omitted log lines named, and a failed present-GPU query no longer resurrects removed adapters.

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
