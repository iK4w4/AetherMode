//! Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.
//!
//! OS layer. Windows: native powrprof + registry + display APIs, no scripts,
//! no subprocess, no external app or tool of any kind. Other OSes: honest stub
//! so logic tests run anywhere.

use crate::core::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Where config and data live. Portable first: beside the exe, so a
/// brand-new Windows needs no install and no leftover state. If that
/// folder is not writable (Program Files, read-only media), fall back
/// to %LOCALAPPDATA%\AetherMode instead of failing. The choice is
/// probed once per process and cached, so config, backups and exports
/// always agree on one home.
/// Home choice, pure for tests: an existing fallback config wins
/// (both-exist rule); otherwise an existing beside-exe config pins
/// home beside the exe even when that folder is not writable, so a
/// portable config on read-only media is loaded instead of being
/// ignored for fallback defaults; writability only decides when no
/// config exists anywhere yet.
fn prefer_beside_home(beside_config: bool, fallback_config: bool, beside_writable: bool) -> bool {
    !fallback_config && (beside_config || beside_writable)
}

/// Plan deletion fails closed: a candidate may be deleted only
/// when the active plan was read and is a different plan. An
/// unreadable active plan (None) is never treated as "not this
/// one", so a failed read cannot turn into a deletion attempt
/// against the plan the machine is running.
#[cfg_attr(not(windows), allow(dead_code))]
fn plan_delete_allowed(active_guid: Option<&str>, candidate_guid: &str) -> bool {
    // same_guid trims: a padded snapshot GUID naming the active
    // plan is the active plan, never a deletable different one.
    active_guid.is_some_and(|active| !same_guid(active, candidate_guid))
}

/// PDH rate counters average over the interval since the last
/// collection. After polling paused (hidden dashboard, sleep), the
/// first collection is a historical average over the whole gap, not
/// live load: it only re-primes, and the next fresh-interval
/// collection publishes the first real value.
#[cfg_attr(not(windows), allow(dead_code))]
fn pdh_gap_needs_reprime(gap: std::time::Duration) -> bool {
    gap > std::time::Duration::from_secs(5)
}

/// Recorded GUIDs for the pre-cleanup snapshot: the surviving pair
/// plus every duplicate about to be deleted, so a crash between
/// publishing the snapshot and deleting cannot orphan a duplicate
/// as an unrecorded plan nothing later touches. Deleted GUIDs are
/// removed by the post-cleanup rewrite; keeping one whose deletion
/// already happened is harmless (rollback checks existence).
#[cfg_attr(not(windows), allow(dead_code))]
fn pre_cleanup_recorded_guids(
    pair: &[String],
    delete_candidates: &[String],
) -> (Vec<String>, usize) {
    merge_failed_plan_deletes(pair, delete_candidates)
}

/// How many of the pending duplicate deletions may run in the next
/// pre-cleanup batch: only as many as fit in the snapshot's
/// 16-GUID record beside the surviving pair and the failures
/// already recorded from earlier batches. A duplicate is never
/// deleted while unrecorded, so a batch that cannot be recorded
/// whole does not run at all; the caller names the remainder.
#[cfg_attr(not(windows), allow(dead_code))]
fn pre_cleanup_batch_len(pair_len: usize, failed_len: usize, pending_len: usize) -> usize {
    pending_len.min(16usize.saturating_sub(pair_len + failed_len))
}

/// Recorded GUIDs eligible to delete to meet the snapshot's
/// 16-GUID cap, oldest first: never the plan this apply just
/// created, and never a plan that cannot be proven different
/// from the active one (active itself, or active unreadable).
/// GUIDs not returned stay recorded; if deleting every eligible
/// one still leaves the record over the cap, the caller aborts
/// instead of untracking a plan that still exists.
#[cfg_attr(not(windows), allow(dead_code))]
fn cap_prune_candidates(
    recorded: &[String],
    active_guid: Option<&str>,
    new_guid: &str,
) -> Vec<String> {
    recorded
        .iter()
        .filter(|guid| !same_guid(guid, new_guid))
        .filter(|guid| plan_delete_allowed(active_guid, guid))
        .cloned()
        .collect()
}

/// Which registry type a restored GPU string carries: the captured
/// original's type when an original is present, else the current
/// value's. Never the OR of both: an original REG_SZ restored over
/// a current REG_EXPAND_SZ (or the reverse) must keep its own
/// type, or %VAR% content silently changes meaning.
#[cfg_attr(not(windows), allow(dead_code))]
fn restore_expand_type(
    original_present: bool,
    original_expand: bool,
    current_expand: bool,
) -> bool {
    if original_present {
        original_expand
    } else {
        current_expand
    }
}

/// Registry type for the value a snapshot records, following the
/// branch gpu_original_to_snapshot took rather than comparing
/// texts (original and current can hold identical text under
/// different types): the captured-original branches carry the
/// original's type, the newer-manual-change branch carries the
/// current value's type.
#[cfg_attr(not(windows), allow(dead_code))]
fn snapshot_expand_type(
    original: Option<&str>,
    last_written: Option<&str>,
    current: Option<&str>,
    original_expand: bool,
    current_expand: bool,
) -> bool {
    match last_written {
        Some(written) if gpu_pref_token_matches(written, current) => {
            // Restore value merges the original token into the
            // current siblings; with no original present the
            // result is the current string stripped, so its type
            // is the current one.
            restore_expand_type(original.is_some(), original_expand, current_expand)
        }
        Some(_) => current_expand,
        None => restore_expand_type(original.is_some(), original_expand, current_expand),
    }
}

/// STORAGE_BUS_TYPE labels. 8 is RAID and 16 is Storage Spaces;
/// they were swapped, mislabeling both. Kind stays Unknown for
/// both: neither says whether the media spins.
#[cfg_attr(not(windows), allow(dead_code))]
fn storage_bus_label(bus_type: u32, incurs_seek: Option<bool>) -> (StorageKind, String) {
    match bus_type {
        17 => (StorageKind::Nvme, "NVMe".to_string()),
        11 => (
            match incurs_seek {
                Some(true) => StorageKind::Hdd,
                Some(false) => StorageKind::Sata,
                None => StorageKind::Unknown,
            },
            "SATA".to_string(),
        ),
        3 => (
            match incurs_seek {
                Some(true) => StorageKind::Hdd,
                Some(false) => StorageKind::Sata,
                None => StorageKind::Unknown,
            },
            "ATA".to_string(),
        ),
        7 => (StorageKind::Unknown, "USB".to_string()),
        10 => (StorageKind::Unknown, "SAS".to_string()),
        8 => (StorageKind::Unknown, "RAID".to_string()),
        16 => (StorageKind::Unknown, "Storage Spaces".to_string()),
        _ => (StorageKind::Unknown, String::new()),
    }
}

/// Exactly-two verdict for the mode-plan count: same-named plans
/// this app must leave alone (unrecorded user plans, protected
/// built-ins carrying a mode name) explain their share of the
/// count, so the recorded pair being exact is not a cleanup
/// failure. An unreadable count stays a failure.
#[cfg_attr(not(windows), allow(dead_code))]
fn mode_plan_count_ok(
    maximum_count: Option<usize>,
    efficient_count: Option<usize>,
    explained_maximum: usize,
    explained_efficient: usize,
) -> bool {
    maximum_count == Some(1 + explained_maximum) && efficient_count == Some(1 + explained_efficient)
}

/// A snapshot GPU entry under HKU\<SID> may be restored only when
/// that SID matches a known user of this session: this process's
/// user (HKCU owner) or the signed-in interactive user. The known
/// SIDs are passed explicitly, never derived from the target-hive
/// list: that list omits HKU exactly when both users are the same
/// (or the interactive user is unknown), which used to read as
/// "nobody known" and allow any other user's hive. Only when
/// BOTH SIDs are unknown is the entry allowed (plausibility was
/// already validated), so rollback is not stranded by a transient
/// identification failure on both sides at once.
#[cfg_attr(not(windows), allow(dead_code))]
fn rollback_hive_allowed(
    hive: &str,
    current_sid: Option<&str>,
    interactive_sid: Option<&str>,
) -> bool {
    let Some(sid) = hive.get(4..).filter(|_| {
        hive.get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("HKU\\"))
    }) else {
        return true;
    };
    let known: Vec<&str> = [current_sid, interactive_sid]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|known| !known.is_empty())
        .collect();
    known.is_empty()
        || known
            .iter()
            .any(|known| known.eq_ignore_ascii_case(sid.trim()))
}

fn home_dir() -> PathBuf {
    use std::sync::OnceLock;
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        let beside = exe
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let fallback =
            std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join(APP_NAME));
        // Elevation must not change home: an unelevated copy in
        // Program Files saves to the fallback, then the elevated
        // copy can write beside the exe and would load defaults
        // there, ignoring the user's settings. An existing config
        // pins the home; writability only breaks the tie. When
        // BOTH exist the fallback wins either way: beside-exe
        // writability flips with elevation, so preferring beside
        // there would load different settings elevated vs not.
        let fallback_config = fallback
            .as_ref()
            .map(|f| f.join(config_file_name()).is_file())
            .unwrap_or(false);
        if fallback_config {
            if let Some(fallback) = &fallback {
                if std::fs::create_dir_all(fallback).is_ok() {
                    return fallback.clone();
                }
            }
        }
        let beside_config = beside.join(config_file_name()).is_file();
        if prefer_beside_home(beside_config, fallback_config, dir_writable(&beside)) {
            return beside;
        }
        if let Some(fallback) = fallback {
            if std::fs::create_dir_all(&fallback).is_ok() && dir_writable(&fallback) {
                return fallback;
            }
        }
        beside
    })
    .clone()
}

fn dir_writable(dir: &std::path::Path) -> bool {
    // Unique name, created exclusively: a pre-planted file or
    // symlink at a predictable probe path is never truncated
    // through, and a leftover probe from another copy is not ours.
    use std::sync::atomic::{AtomicU64, Ordering};
    static PROBE_COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..16 {
        let n = PROBE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let probe = dir.join(format!(
            ".aethermode-write-probe-{}-{n}",
            std::process::id()
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(file) => {
                drop(file);
                let _ = std::fs::remove_file(&probe);
                return true;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return false,
        }
    }
    false
}

/// True when the portable folder beside the exe was not writable and
/// the %LOCALAPPDATA% fallback is in use. Shown in the log at startup.
pub fn using_fallback_home() -> bool {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let beside = exe.parent().map(|p| p.to_path_buf());
    beside.as_deref() != Some(home_dir().as_path())
}

pub fn data_dir() -> PathBuf {
    let dir = home_dir().join(data_dir_name());
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Stable home for rollback backups and app state: %LOCALAPPDATA% on
/// Windows, independent of which folder/version of the exe is running.
/// A backup taken by one copy must be found by the next copy in a new
/// folder — beside-the-exe storage broke exactly that. Falls back to the
/// portable data folder when LOCALAPPDATA is unavailable. Reads also
/// check the old beside-the-exe location (migration), writes go here.
pub fn backup_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join(APP_NAME).join(data_dir_name());
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    data_dir()
}

/// Every folder a backup may live in, stable location first, then the
/// legacy beside-the-exe folder. Deduplicated.
pub fn backup_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![backup_dir()];
    let legacy = data_dir();
    if !dirs.contains(&legacy) {
        dirs.push(legacy);
    }
    dirs
}

pub fn config_path() -> PathBuf {
    home_dir().join(config_file_name())
}

/// Write via a unique temp file + flush + write-through rename, so a
/// crash or power cut can never leave a half-written config, state or
/// backup behind, and a save that reported success is not quietly
/// undone by the rename still sitting in cache. The temp name carries
/// the process id and a counter: one shared name meant two overlapping
/// copies (or threads) writing the same file truncated each other's
/// temp and could publish a mix. The temp handle is closed before the
/// rename, a failed write or rename removes its temp, and the original
/// file stays untouched until the rename lands.
pub fn write_atomic(path: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    // Created exclusively, retrying the next counter value: a
    // pre-planted symlink at the predictable temp name (pid +
    // counter from zero) must never be truncated through.
    let mut tmp = path.to_path_buf();
    let mut created = None;
    for _ in 0..64 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut tmp_name = path
            .file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_default();
        tmp_name.push(format!(".tmp-{}-{n}", std::process::id()));
        tmp = path.with_file_name(tmp_name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => {
                created = Some(file);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    let Some(mut file) = created else {
        return Err("could not create a unique temp file".into());
    };
    let result = (|| -> Result<(), String> {
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        publish_file(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// A `write_atomic` temp file left by a dead process:
/// `<file>.tmp-<pid>-<n>`. Only a pid other than this process's own
/// counts: this process may still be writing one on another thread
/// (concurrent writers exist), and a temp from a crashed earlier copy
/// always carries another pid. A reused pid is skipped instead of
/// deleted — a harmless leftover, never a live file.
fn stale_atomic_temp(name: &str) -> bool {
    // Only this app's own atomic-write targets: a user file that
    // merely matches the temp pattern beside the exe is not ours.
    let known = [
        "AetherMode.toml",
        "config.toml",
        "state.json",
        "aethermode-state.json",
        "gpu-pref-originals.json",
        "current.json",
    ];
    if !known.iter().any(|base| {
        name.strip_prefix(base)
            .is_some_and(|rest| rest.starts_with(".tmp-"))
    }) && !(name.starts_with("backup") && name.contains(".json.tmp-"))
        && !(name.starts_with("snapshot") && name.contains(".tmp-"))
    {
        return false;
    }
    let Some((_, tail)) = name.rsplit_once(".tmp-") else {
        return false;
    };
    let Some((pid, n)) = tail.split_once('-') else {
        return false;
    };
    !pid.is_empty()
        && !n.is_empty()
        && pid.bytes().all(|b| b.is_ascii_digit())
        && n.bytes().all(|b| b.is_ascii_digit())
        && pid.parse::<u32>().ok() != Some(std::process::id())
}

/// Remove orphaned atomic-write temps in `dir`, best effort, and
/// return how many went. A crash or power cut between temp creation
/// and publish used to leave one behind forever, so repeated cuts
/// piled junk beside the config, state and backups. Called at
/// startup load, when the single-instance mutex already guarantees
/// no other copy is writing.
pub fn cleanup_stale_atomic_temps(dir: &std::path::Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !stale_atomic_temp(&name) {
            continue;
        }
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false)
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

/// Consume a rolled-back backup: snapshot first, pointer second.
/// The old order deleted the pointer first, so a locked snapshot
/// was stranded unreachable while the error claimed the backup
/// was kept for a retry that could never find it. Now a snapshot
/// that cannot be removed leaves the pointer untouched, so the
/// backup stays reachable and the retry the message promises is
/// real (Err). Once the snapshot is gone the backup is consumed
/// whatever happens to the pointer: a pointer that cannot be
/// removed is a stray file the next apply overwrites, reported
/// as a warning (Ok(Some(..))), never as a kept backup.
#[cfg(any(windows, test))]
fn consume_backup_snapshot(
    snap_path: &std::path::Path,
    pointer: Option<&std::path::Path>,
) -> Result<Option<String>, String> {
    if snap_path.exists() {
        std::fs::remove_file(snap_path)
            .map_err(|e| format!("backup snapshot could not be removed ({e})"))?;
    }
    if let Some(pointer) = pointer {
        if pointer.exists() {
            if let Err(e) = std::fs::remove_file(pointer) {
                return Ok(Some(format!(
                    "the backup is consumed, but its pointer file could not be removed ({e}); the next apply overwrites it"
                )));
            }
        }
    }
    Ok(None)
}

/// Transient Windows publish failures worth a short bounded retry: an
/// antivirus or indexer briefly holding the file open reports sharing
/// violation (32) or access denied (5), and one instant failure used
/// to abort a config save or the whole apply's backup.
#[cfg(any(windows, test))]
fn publish_retryable(code: i32) -> bool {
    code == 5 || code == 32
}

/// Rename the flushed temp over the destination. On Windows this is
/// MoveFileExW with REPLACE_EXISTING | WRITE_THROUGH, which does not
/// return until the move is performed on disk; a plain rename can
/// return while the new name is still only in cache, so a power cut
/// right after a reported save could bring the old file back (or lose
/// a fresh backup's pointer). Elsewhere rename plus a parent-folder
/// flush gives the same ordering.
#[cfg(windows)]
fn publish_file(tmp: &std::path::Path, path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let wide =
        |p: &std::path::Path| -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() };
    let (from, to) = (wide(tmp), wide(path));
    // Bounded: at most ~200 ms, and only while Windows reports a
    // transient lock; every other error fails at once, original kept.
    for attempt in 0..10 {
        let ok = unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok != 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        let retryable = err.raw_os_error().is_some_and(publish_retryable);
        if !retryable || attempt == 9 {
            return Err(err.to_string());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    unreachable!("the retry loop always returns")
}

#[cfg(not(windows))]
fn publish_file(tmp: &std::path::Path, path: &std::path::Path) -> Result<(), String> {
    std::fs::rename(tmp, path).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let dir = std::fs::File::open(parent).map_err(|e| e.to_string())?;
        dir.sync_all().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Preservation copy that survives a power cut: plain `fs::copy`
/// can sit in cache while the synced replacement of the original
/// is already durable, losing the only backup exactly when it is
/// needed. Copy, then flush the destination to disk.
fn copy_synced(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<u64> {
    // Exclusive create: every caller passes a unique preservation
    // name that must never overwrite an earlier copy. Plain
    // fs::copy truncated an existing destination and followed a
    // pre-planted (even dangling) symlink at that name, writing
    // the preserved bytes over some other file instead.
    use std::io::Write;
    let mut src = std::fs::File::open(from)?;
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    let copied = std::io::copy(&mut src, &mut dst)?;
    dst.flush()?;
    dst.sync_all()?;
    Ok(copied)
}

/// A preservation name is taken when anything sits there, a
/// dangling symlink included: `exists()` follows the link and
/// calls a dangling one free, so the copy landed through it.
fn path_taken(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Append a plan GUID unless already recorded, case-insensitively:
/// the snapshot validator rejects case-variant duplicates, so a
/// legacy uppercase recording plus the lowercase form of the same
/// plan used to invalidate the app's own backup at rewrite time.
#[cfg_attr(not(windows), allow(dead_code))]
fn push_guid_ci(list: &mut Vec<String>, guid: &str) {
    if !list.iter().any(|g| g.eq_ignore_ascii_case(guid)) {
        list.push(guid.to_string());
    }
}

/// Load config with self-healing. A missing file gets defaults written.
/// A broken file is backed up to .bad first; if that backup fails the
/// original is left untouched. Other read errors never overwrite the file.
pub fn load_config() -> (Config, Vec<String>) {
    let path = config_path();
    let mut notes: Vec<String> = Vec::new();
    if let Some(parent) = path.parent() {
        let removed = cleanup_stale_atomic_temps(parent);
        if removed > 0 {
            notes.push(format!(
                "Removed {removed} orphaned temp file(s) left by an interrupted save."
            ));
        }
    }
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
        notes.push(
            "Config file is implausibly large and was not read; defaults are in use for this session and the file was left untouched."
                .into(),
        );
        return (Config::default(), notes);
    }
    match std::fs::read_to_string(&path) {
        Ok(text) => match Config::from_toml(&text) {
            Ok((cfg, mut parsed_notes)) => {
                notes.append(&mut parsed_notes);
                (cfg, notes)
            }
            Err(e) => {
                let bad = unique_bad_path(&path);
                match copy_synced(&path, &bad) {
                    Ok(_) => {
                        let cfg = Config::default();
                        match cfg.to_toml().and_then(|text| write_atomic(&path, &text)) {
                            Ok(()) => {
                                notes.push(format!(
                                    "Config was broken ({e}). Backed up to {} and defaults restored.",
                                    bad.display()
                                ));
                                (cfg, notes)
                            }
                            Err(w) => {
                                notes.push(format!(
                                    "Config was broken ({e}). Backed up to {}, but writing defaults failed: {w}",
                                    bad.display()
                                ));
                                (cfg, notes)
                            }
                        }
                    }
                    Err(copy_err) => {
                        notes.push(format!(
                            "Config was broken ({e}) and backing it up failed ({copy_err}). Original file left untouched; defaults are in use for this session."
                        ));
                        (Config::default(), notes)
                    }
                }
            }
        },
        // Invalid UTF-8 is corruption, not a transient read error:
        // heal it like a parse failure, or every later save aborts
        // forever on the unreadable file.
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            let bad = unique_bad_path(&path);
            match copy_synced(&path, &bad) {
                Ok(_) => {
                    let cfg = Config::default();
                    match cfg.to_toml().and_then(|text| write_atomic(&path, &text)) {
                        Ok(()) => notes.push(format!(
                            "Config was not valid text ({e}). Backed up to {} and defaults restored.",
                            bad.display()
                        )),
                        Err(w) => notes.push(format!(
                            "Config was not valid text ({e}). Backed up to {}, but writing defaults failed: {w}",
                            bad.display()
                        )),
                    }
                    (cfg, notes)
                }
                Err(copy_err) => {
                    notes.push(format!(
                        "Config was not valid text ({e}) and backing it up failed ({copy_err}). Original file left untouched; defaults are in use for this session."
                    ));
                    (Config::default(), notes)
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let cfg = Config::default();
            match cfg.to_toml().and_then(|text| write_atomic(&path, &text)) {
                Ok(()) => {
                    notes.push(format!("Created default config at {}", path.display()));
                    (cfg, notes)
                }
                Err(w) => {
                    notes.push(format!(
                        "Could not create config at {}: {w}",
                        path.display()
                    ));
                    (cfg, notes)
                }
            }
        }
        Err(e) => {
            notes.push(format!(
                "Config could not be read ({e}). File left untouched; defaults are in use for this session."
            ));
            (Config::default(), notes)
        }
    }
}

/// First free `.toml.bad` name beside the config: an earlier broken
/// config backup is never overwritten by a later one.
fn unique_bad_path(path: &std::path::Path) -> PathBuf {
    let first = path.with_extension("toml.bad");
    if !path_taken(&first) {
        return first;
    }
    for n in 2..1000 {
        let candidate = path.with_extension(format!("toml.bad{n}"));
        if !path_taken(&candidate) {
            return candidate;
        }
    }
    // All 999 numbered slots are taken: returning `first` here would
    // let the caller's copy silently overwrite the oldest
    // broken-config backup — the one thing this function promises
    // never to do. Fall back to a pid + timestamp + counter name
    // that cannot collide with any numbered slot.
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static BAD_COUNTER: AtomicU64 = AtomicU64::new(0);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    path.with_extension(format!(
        "toml.bad-{}-{stamp}-{}",
        std::process::id(),
        BAD_COUNTER.fetch_add(1, AtomicOrdering::Relaxed)
    ))
}

/// First free `.toml.bak` name beside the config: an earlier reset
/// backup is never overwritten by a later one.
fn unique_bak_path(path: &std::path::Path) -> PathBuf {
    let first = path.with_extension("toml.bak");
    if !path_taken(&first) {
        return first;
    }
    for n in 2..1000 {
        let candidate = path.with_extension(format!("toml.bak{n}"));
        if !path_taken(&candidate) {
            return candidate;
        }
    }
    // All 999 numbered slots are taken: returning `first` here would
    // let the caller's copy silently overwrite the oldest
    // reset backup — the one thing this function promises never to
    // do. Fall back to a pid + timestamp + counter name that cannot
    // collide with any numbered slot.
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static BAK_COUNTER: AtomicU64 = AtomicU64::new(0);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    path.with_extension(format!(
        "toml.bak-{}-{stamp}-{}",
        std::process::id(),
        BAK_COUNTER.fetch_add(1, AtomicOrdering::Relaxed)
    ))
}

/// Back up the current config file before a destructive overwrite
/// (Reset to defaults): a misclicked Reset must not silently destroy
/// the only copy of the user's GPU pins, startup lists and
/// thresholds. Returns the backup path, or None when no config file
/// exists yet. A copy failure is an error: the caller must abort the
/// reset, never overwrite without a backup.
pub fn backup_config() -> Result<Option<PathBuf>, String> {
    backup_config_file(&config_path())
}

pub fn backup_config_file(path: &std::path::Path) -> Result<Option<PathBuf>, String> {
    match std::fs::metadata(path) {
        Ok(_) => {
            let bak = unique_bak_path(path);
            copy_synced(path, &bak).map_err(|e| {
                format!(
                    "Could not back up {} to {} ({e}); reset aborted, original untouched.",
                    path.display(),
                    bak.display()
                )
            })?;
            Ok(Some(bak))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "Could not read {} to back it up ({e}); reset aborted, original untouched.",
            path.display()
        )),
    }
}

pub fn save_config(cfg: &Config) -> Result<(), String> {
    let path = config_path();
    // Self-heal must never destroy the preserved original: if the file
    // on disk cannot be read or parsed, back it up uniquely first and
    // abort the save when that backup fails.
    // Same 1 MB cap as load: a huge replacement file is backed up
    // unread instead of read fully into memory.
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
        let bad = unique_bad_path(&path);
        copy_synced(&path, &bad).map_err(|e| {
            format!(
                "Existing config is implausibly large and backing it up to {} failed ({e}); save aborted, original untouched.",
                bad.display()
            )
        })?;
        return cfg.to_toml().and_then(|text| write_atomic(&path, &text));
    }
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            if Config::from_toml(&text).is_err() {
                let bad = unique_bad_path(&path);
                copy_synced(&path, &bad).map_err(|e| {
                    format!(
                        "Existing config is broken and backing it up to {} failed ({e}); save aborted, original untouched.",
                        bad.display()
                    )
                })?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            let bad = unique_bad_path(&path);
            copy_synced(&path, &bad).map_err(|copy_err| {
                format!(
                    "Existing config is not valid text and backing it up to {} failed ({copy_err}); save aborted, original untouched.",
                    bad.display()
                )
            })?;
        }
        Err(e) => {
            return Err(format!(
                "Existing config could not be read ({e}); save aborted, original untouched."
            ));
        }
    }
    cfg.to_toml().and_then(|text| write_atomic(&path, &text))
}

/// Small persisted UI state: last applied mode, theme, open tab.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub last_mode: Option<String>,
    pub last_apply_time: String,
    pub verify_ok: bool,
    pub theme: String,
    pub tab: String,
    /// True once the first-launch scan has been shown and dismissed.
    /// Existing installs without the field see the scan once.
    pub scan_seen: bool,
    /// True once the three-step first-apply guide has done its job:
    /// a mode was applied and verified, or the user hid the guide.
    /// Until then it stays on Scan and Dashboard, so quitting before
    /// the first apply resumes the guide next launch instead of
    /// losing it. Existing installs with a mode already applied
    /// never see it; the field only records the hide.
    pub guide_done: bool,
    /// Live dashboard update speed label ("normal" / "low" / "paused").
    /// A display preference like the theme, not a mode setting: it
    /// applies at once and never waits for Save or Apply.
    pub live_update_speed: String,
    /// Release version whose update banner the user dismissed with
    /// Later. That version stops nagging on the Dashboard; the About
    /// badge stays until it is installed, and a newer version banners
    /// again.
    pub update_dismissed_version: String,
    /// Unknown fields from a newer build, preserved on save like
    /// config extras instead of silently deleted.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            last_mode: None,
            last_apply_time: String::new(),
            verify_ok: false,
            theme: "dark".into(),
            tab: "dashboard".into(),
            scan_seen: false,
            guide_done: false,
            live_update_speed: "normal".into(),
            update_dismissed_version: String::new(),
            extra: serde_json::Map::new(),
        }
    }
}

fn state_path() -> PathBuf {
    backup_dir().join("state.json")
}

/// Parse saved state, salvaging field by field. One field with the
/// wrong type (a hand edit, an older or newer copy writing a shape
/// this build does not know) used to fail the whole parse, so the
/// last applied mode, theme and guide progress all reset silently
/// and the next save overwrote the file, destroying the evidence.
/// Now every readable field survives, each unreadable one falls back
/// to its default and is named, and only text that is not a JSON
/// object at all is unsalvageable.
fn parse_state(text: &str) -> Option<(AppState, Vec<&'static str>)> {
    // A BOM from a text editor is not corruption.
    let text = text.trim_start_matches('\u{feff}');
    if let Ok(state) = serde_json::from_str::<AppState>(text) {
        // Well-typed is not enough: an unknown mode name still goes
        // through salvage below so it is named and dropped alone.
        let mode_known = state
            .last_mode
            .as_deref()
            .is_none_or(|mode| mode == "Maximum" || mode == "Efficient");
        if mode_known {
            return Some((state, Vec::new()));
        }
    }
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let object = value.as_object()?;
    let mut state = AppState::default();
    let mut bad = Vec::new();
    macro_rules! salvage {
        ($field:ident) => {
            if let Some(raw) = object.get(stringify!($field)) {
                match serde_json::from_value(raw.clone()) {
                    Ok(parsed) => state.$field = parsed,
                    Err(_) => bad.push(stringify!($field)),
                }
            }
        };
    }
    salvage!(last_mode);
    salvage!(last_apply_time);
    salvage!(verify_ok);
    salvage!(theme);
    salvage!(tab);
    salvage!(scan_seen);
    salvage!(guide_done);
    salvage!(live_update_speed);
    salvage!(update_dismissed_version);
    const KNOWN: [&str; 9] = [
        "last_mode",
        "last_apply_time",
        "verify_ok",
        "theme",
        "tab",
        "scan_seen",
        "guide_done",
        "live_update_speed",
        "update_dismissed_version",
    ];
    for (key, raw) in object {
        if !KNOWN.contains(&key.as_str()) {
            state.extra.insert(key.clone(), raw.clone());
        }
    }
    // A mode name this build does not know must not be shown as the
    // last applied mode; it is one bad field, not a lost state.
    if let Some(mode) = &state.last_mode {
        if mode != "Maximum" && mode != "Efficient" {
            state.last_mode = None;
            bad.push("last_mode");
        }
    }
    Some((state, bad))
}

/// First free `.bad` name beside a file, full name kept
/// (`state.json.bad`, then `state.json.bad2`): an earlier broken
/// copy is never overwritten by a later one.
fn unique_sibling_bad(path: &std::path::Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let first = path.with_file_name(format!("{name}.bad"));
    if !path_taken(&first) {
        return first;
    }
    for n in 2..1000 {
        let candidate = path.with_file_name(format!("{name}.bad{n}"));
        if !path_taken(&candidate) {
            return candidate;
        }
    }
    // All 999 numbered slots are taken: returning `first` here would
    // let the caller's copy silently overwrite the oldest
    // broken-state backup — the same promise run 11 fixed for the
    // config path. Fall back to a pid + timestamp + counter name
    // that cannot collide with any numbered slot.
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static SIBLING_BAD_COUNTER: AtomicU64 = AtomicU64::new(0);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    path.with_file_name(format!(
        "{name}.bad-{}-{stamp}-{}",
        std::process::id(),
        SIBLING_BAD_COUNTER.fetch_add(1, AtomicOrdering::Relaxed)
    ))
}

/// Load state with self-healing, mirroring the config: a broken file
/// is copied aside first (renaming aside is reversible, deleting is
/// not), readable fields are salvaged, the healed state is written
/// back only when that copy succeeded, and every step is named in
/// the returned notes for the log. An unsalvageable file in the
/// stable folder still falls through to a readable legacy copy.
fn load_state_from(dirs: &[PathBuf]) -> (AppState, Vec<String>) {
    let mut notes = Vec::new();
    for dir in dirs {
        let removed = cleanup_stale_atomic_temps(dir);
        if removed > 0 {
            notes.push(format!(
                "Removed {removed} orphaned temp file(s) left by an interrupted save in {}.",
                dir.display()
            ));
        }
    }
    let mut heal_target: Option<PathBuf> = None;
    for dir in dirs {
        let path = dir.join("state.json");
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
            notes.push(format!(
                "Saved state at {} is implausibly large and was not read; file left untouched.",
                path.display()
            ));
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            // Invalid UTF-8 is corruption: back it up and heal,
            // never dead-end every later save.
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                let bad_path = unique_sibling_bad(&path);
                match copy_synced(&path, &bad_path) {
                    Ok(_) => {
                        if heal_target.is_none() {
                            heal_target = Some(path.clone());
                        }
                        notes.push(format!(
                            "Saved state at {} was not valid text; backed up to {} and left in place while any older copy is tried.",
                            path.display(),
                            bad_path.display()
                        ));
                    }
                    Err(copy_err) => notes.push(format!(
                        "Saved state at {} was not valid text and backing it up to {} failed ({copy_err}); original left untouched.",
                        path.display(),
                        bad_path.display()
                    )),
                }
                continue;
            }
            Err(e) => {
                notes.push(format!(
                    "Saved state at {} could not be read ({e}); file left untouched.",
                    path.display()
                ));
                continue;
            }
        };
        match parse_state(&text) {
            Some((state, bad)) if bad.is_empty() => {
                // A readable legacy copy after a corrupt stable
                // file: heal the stable file now, or every launch
                // copies another .bad beside it.
                if let Some(target) = heal_target.take() {
                    if let Ok(text) = serde_json::to_string_pretty(&state) {
                        if write_atomic(&target, &text).is_ok() {
                            notes.push(format!(
                                "Saved state at {} was repaired from the readable older copy.",
                                target.display()
                            ));
                        }
                    }
                }
                return (state, notes);
            }
            Some((state, bad)) => {
                let bad_path = unique_sibling_bad(&path);
                match copy_synced(&path, &bad_path) {
                    Ok(_) => {
                        let healed = serde_json::to_string_pretty(&state)
                            .map_err(|e| e.to_string())
                            .and_then(|text| write_atomic(&path, &text));
                        notes.push(match healed {
                            Ok(()) => format!(
                                "Saved state had unreadable field(s) ({}); the rest was kept, the original was backed up to {} and the file was repaired.",
                                bad.join(", "),
                                bad_path.display()
                            ),
                            Err(w) => format!(
                                "Saved state had unreadable field(s) ({}); the rest was kept for this session and the original was backed up to {}, but repairing the file failed: {w}",
                                bad.join(", "),
                                bad_path.display()
                            ),
                        });
                    }
                    Err(copy_err) => notes.push(format!(
                        "Saved state had unreadable field(s) ({}); the rest was kept for this session, but backing the original up to {} failed ({copy_err}).",
                        bad.join(", "),
                        bad_path.display()
                    )),
                }
                // A readable legacy copy after a corrupt stable file:
                // heal the stable file now, or every launch copies
                // another .bad beside it — the clean-copy branch above
                // does this, the partial branch must too.
                if let Some(target) = heal_target.take() {
                    if let Ok(text) = serde_json::to_string_pretty(&state) {
                        if write_atomic(&target, &text).is_ok() {
                            notes.push(format!(
                                "Saved state at {} was repaired from the readable older copy.",
                                target.display()
                            ));
                        }
                    }
                }
                return (state, notes);
            }
            None => {
                let bad_path = unique_sibling_bad(&path);
                match copy_synced(&path, &bad_path) {
                    Ok(_) => {
                        // Heal after any older copy is tried, or a
                        // new .bad copy piles up every launch.
                        if heal_target.is_none() {
                            heal_target = Some(path.clone());
                        }
                        notes.push(format!(
                            "Saved state at {} was unreadable; backed up to {} and left in place while any older copy is tried.",
                            path.display(),
                            bad_path.display()
                        ));
                    }
                    Err(copy_err) => notes.push(format!(
                        "Saved state at {} was unreadable and backing it up to {} failed ({copy_err}); original left untouched.",
                        path.display(),
                        bad_path.display()
                    )),
                }
            }
        }
    }
    let state = AppState::default();
    if let Some(path) = heal_target {
        if let Ok(text) = serde_json::to_string_pretty(&state) {
            if write_atomic(&path, &text).is_ok() {
                notes.push(format!(
                    "Saved state at {} was repaired with defaults; the unreadable original stays backed up beside it.",
                    path.display()
                ));
            }
        }
    }
    (state, notes)
}

pub fn load_state() -> (AppState, Vec<String>) {
    // Stable location first, legacy beside-the-exe state as migration.
    load_state_from(&backup_dirs())
}

pub fn save_state(state: &AppState) -> Result<(), String> {
    save_state_to(&state_path(), state)
}

/// Save state without destroying a preserved broken file: load
/// leaves an unreadable state.json in place when its .bad copy
/// fails (or it is implausibly large), and the next routine save
/// used to overwrite that only copy. Mirror save_config: back a
/// broken existing file up uniquely first, abort when that fails.
fn save_state_to(path: &std::path::Path, state: &AppState) -> Result<(), String> {
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
        let bad = unique_sibling_bad(path);
        copy_synced(path, &bad).map_err(|e| {
            format!(
                "Existing saved state is implausibly large and backing it up to {} failed ({e}); save aborted, original untouched.",
                bad.display()
            )
        })?;
    } else {
        match crate::update::read_small_text(path, 1_000_000) {
            Some(text) => {
                if parse_state(&text).is_none_or(|(_, bad)| !bad.is_empty()) {
                    let bad = unique_sibling_bad(path);
                    copy_synced(path, &bad).map_err(|e| {
                        format!(
                            "Existing saved state is broken and backing it up to {} failed ({e}); save aborted, original untouched.",
                            bad.display()
                        )
                    })?;
                }
            }
            None if !path.exists() => {}
            None => {
                // Invalid UTF-8 is corruption that heals (backed up
                // first); a genuine read failure still aborts.
                let invalid_utf8 = std::fs::read(path)
                    .map(|bytes| String::from_utf8(bytes).is_err())
                    .unwrap_or(false);
                if invalid_utf8 {
                    let bad = unique_sibling_bad(path);
                    copy_synced(path, &bad).map_err(|e| {
                        format!(
                            "Existing saved state is not valid text and backing it up to {} failed ({e}); save aborted, original untouched.",
                            bad.display()
                        )
                    })?;
                } else {
                    return Err(
                        "Existing saved state could not be read; save aborted, original untouched."
                            .into(),
                    );
                }
            }
        }
    }
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    write_atomic(path, &text)
}

/// True when a rollback snapshot is actually available: the pointer file
/// names a backup that exists, or a legacy single backup from an older
/// version is present. A per-mode backup file with no pointer is an
/// orphan (a failed apply cleans it up) and does not count.
#[cfg(windows)]
pub fn has_backup() -> bool {
    // A backup only counts when it actually loads and validates: a
    // corrupt snapshot must not enable a Roll back button that can
    // only fail.
    win::snapshot_usable()
}

#[cfg(not(windows))]
pub fn has_backup() -> bool {
    for dir in backup_dirs() {
        if let Some(mode_label) = crate::update::read_small_text(&dir.join("last-backup.txt"), 1024)
        {
            let label = mode_label.trim();
            if label == "Maximum" || label == "Efficient" {
                let path = dir.join(format!("backup-{}.json", label.to_ascii_lowercase()));
                if path.is_file() {
                    return true;
                }
            }
        }
        if dir.join("last-backup.json").is_file() {
            return true;
        }
    }
    false
}

/// Local time as "YYYY-MM-DD HH:MM" for reports and the status line.
#[cfg(windows)]
pub fn now_string() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute
    )
}

#[cfg(not(windows))]
pub fn now_string() -> String {
    // UTC civil conversion from Unix seconds (no date crate needed).
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (hh, mm) = (tod / 3600, (tod % 3600) / 60);
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02} UTC")
}

/// Open a file or folder with the system handler.
#[cfg(windows)]
pub fn open_path(path: &std::path::Path) -> Result<(), String> {
    win::shell_open(&path.display().to_string())
}

#[cfg(not(windows))]
pub fn open_path(_path: &std::path::Path) -> Result<(), String> {
    // Standalone rule: never spawn another program, not even a file
    // opener. The Windows build uses the Shell API on a user click.
    Err("Opening folders needs Windows.".into())
}

/// Add-app file picker (Windows common dialog). None = cancelled.
#[cfg(windows)]
pub fn pick_exe_file() -> Option<PathBuf> {
    win::pick_exe_file()
}

#[cfg(not(windows))]
pub fn pick_exe_file() -> Option<PathBuf> {
    None
}

/// The exe's own icon as (width, height, RGBA). None = no icon.
#[cfg(windows)]
pub fn exe_icon_rgba(path: &std::path::Path) -> Option<(u32, u32, Vec<u8>)> {
    win::exe_icon_rgba(path)
}

#[cfg(not(windows))]
pub fn exe_icon_rgba(_path: &std::path::Path) -> Option<(u32, u32, Vec<u8>)> {
    None
}

#[cfg(windows)]
pub fn app_running(path: &std::path::Path) -> bool {
    win::app_running(path)
}

#[cfg(not(windows))]
pub fn app_running(_path: &std::path::Path) -> bool {
    false
}

#[cfg(windows)]
pub fn launch_app(path: &std::path::Path, pref: Option<u32>) -> Result<(), String> {
    win::launch_app(path, pref)
}

#[cfg(not(windows))]
pub fn launch_app(_path: &std::path::Path, _pref: Option<u32>) -> Result<(), String> {
    Err("Launching apps needs Windows.".into())
}

#[cfg(windows)]
pub fn restart_app(path: &std::path::Path, pref: Option<u32>) -> Result<String, String> {
    win::restart_app(path, pref)
}

#[cfg(not(windows))]
pub fn restart_app(_path: &std::path::Path, _pref: Option<u32>) -> Result<String, String> {
    Err("Restarting apps needs Windows.".into())
}

/// Resolve an added app to the real program exe: Squirrel installs
/// (Discord and friends) are picked as Update.exe or an old
/// app-<version> folder, but Windows keys the GPU preference by
/// the running program's exact path. Returns the newest matching
/// exe, or the normalized path itself when not Squirrel-shaped.
pub fn resolve_gpu_app_path(path: &str) -> String {
    let norm = normalize_windows_path(path);
    squirrel_resolve(&norm, &|p| std::path::Path::new(p).is_file(), &|dir| {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default()
    })
    .unwrap_or(norm)
}

fn gpu_pref_originals_path() -> PathBuf {
    backup_dir().join("gpu-pref-originals.json")
}

/// Original preference values captured before the first immediate
/// write for an added app, so a later mode apply snapshots the
/// true pre-AetherMode value and rollback restores it exactly.
fn load_gpu_pref_originals() -> serde_json::Map<String, serde_json::Value> {
    let path = gpu_pref_originals_path();
    // Capped read; a corrupt or huge file is preserved beside the
    // original before any save can replace it, so captured
    // rollback originals are never silently destroyed.
    let Ok(meta) = std::fs::metadata(&path) else {
        return Default::default();
    };
    let parsed = (meta.len() <= 1_000_000)
        .then(|| std::fs::read_to_string(&path).ok())
        .flatten()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.as_object().cloned());
    match parsed {
        Some(map) => map,
        None => {
            preserve_broken_file(&path);
            Default::default()
        }
    }
}

/// Copy a broken file aside without ever overwriting an earlier
/// broken copy, and without piling up a fresh copy on every load
/// of the same broken bytes: an identical `.bad*` sibling already
/// preserves them. The old first-`.bad`-only rule silently let a
/// later save destroy a second, different broken originals file
/// (and the rollback captures inside it) once one `.bad` existed.
/// Byte equality without loading either file: chunked compare,
/// false on any read error (unknown is not identical).
fn files_equal(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::io::Read;
    let (Ok(mut fa), Ok(mut fb)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let mut ba = [0u8; 8192];
    let mut bb = [0u8; 8192];
    loop {
        let (Ok(na), Ok(nb)) = (fa.read(&mut ba), fb.read(&mut bb)) else {
            return false;
        };
        if na != nb || ba[..na] != bb[..nb] {
            return false;
        }
        if na == 0 {
            return true;
        }
    }
}

fn preserve_broken_file(path: &std::path::Path) {
    // Implausibly large: preserve by copy, never by reading it in.
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        // Same size is not same bytes: a second, different large
        // broken file used to count as already preserved, and the
        // next save destroyed it. Compare content in chunks,
        // never reading either file whole.
        let already = (0..1000).any(|n| {
            let candidate = if n == 0 {
                path.with_file_name(format!("{name}.bad"))
            } else {
                path.with_file_name(format!("{name}.bad{}", n + 1))
            };
            std::fs::metadata(&candidate).map(|m| m.len()).unwrap_or(0) == size
                && files_equal(path, &candidate)
        });
        if !already {
            let _ = copy_synced(path, &unique_sibling_bad(path));
        }
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    for n in 0..1000 {
        let candidate = if n == 0 {
            path.with_file_name(format!("{name}.bad"))
        } else {
            path.with_file_name(format!("{name}.bad{}", n + 1))
        };
        if !path_taken(&candidate) {
            break;
        }
        if std::fs::read(&candidate).is_ok_and(|kept| kept == bytes) {
            return;
        }
    }
    let _ = copy_synced(path, &unique_sibling_bad(path));
}

/// Serializes every read-modify-write of the GPU originals map:
/// two immediate writes (or a write racing a clear) each loading,
/// editing and saving the whole map could otherwise drop the
/// other's captured original, and rollback would then delete a
/// preference that existed before AetherMode.
fn gpu_originals_lock() -> std::sync::MutexGuard<'static, ()> {
    use std::sync::{Mutex, OnceLock};
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Hives a GPU preference must land in right now (see
/// core::gpu_pref_hives): HKCU, plus the signed-in user's hive
/// when this process runs as a different admin.
pub fn gpu_pref_target_hives() -> Vec<String> {
    #[cfg(windows)]
    {
        gpu_pref_hives(
            win::current_user_sid().as_deref(),
            win::interactive_user_sid().as_deref(),
        )
    }
    #[cfg(not(windows))]
    {
        vec!["HKCU".to_string()]
    }
}

/// Why HKCU alone cannot be proven to be the signed-in user's hive,
/// or None when it can (same SID both sides, or the signed-in
/// user's HKU hive is also targeted). Unknown is not success: when
/// this process runs as a different admin and the interactive user
/// cannot be identified, a GPU preference written to HKCU may land
/// in the admin's hive and never reach the signed-in user's apps.
/// Callers must surface this instead of reporting plain success.
#[cfg_attr(not(windows), allow(dead_code))]
fn gpu_pref_hive_warning_for(
    current_sid: Option<&str>,
    interactive_sid: Option<&str>,
) -> Option<String> {
    match (current_sid, interactive_sid) {
        (Some(cur), Some(inter)) if cur.eq_ignore_ascii_case(inter) => None,
        // The HKU copy is only targeted when BOTH SIDs are known
        // and differ (core::gpu_pref_hives). An unknown current
        // SID with a known interactive SID still writes HKCU
        // alone, so it must warn, not claim the signed-in hive.
        (Some(_), Some(inter)) if is_interactive_user_sid(inter) => None,
        _ => Some(
            "the signed-in user could not be identified, so this may have landed in a different admin's hive and not reach the signed-in user's apps"
                .to_string(),
        ),
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn gpu_pref_hive_warning() -> Option<String> {
    #[cfg(windows)]
    {
        gpu_pref_hive_warning_for(
            win::current_user_sid().as_deref(),
            win::interactive_user_sid().as_deref(),
        )
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// A SID that may name the signed-in interactive user. The
/// well-known service accounts (SYSTEM, LOCAL SERVICE, NETWORK
/// SERVICE) are never that user: a shell process somehow running
/// as SYSTEM must not become a GPU-preference hive target, and
/// de-elevation must never launch an app with a SYSTEM token.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_interactive_user_sid(sid: &str) -> bool {
    is_plausible_sid(sid)
        && !matches!(
            sid.to_ascii_uppercase().as_str(),
            "S-1-5-18" | "S-1-5-19" | "S-1-5-20"
        )
}

/// GPU preferences and launches are for programs: a `.bat`/`.cmd`
/// (or extensionless) config entry must never receive a pin the
/// snapshot validator would then reject (aborting every apply),
/// and must never be spawned as if it were the app.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_exe_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".exe")
}

/// Does a stored GPU preference string prove the write landed?
/// Preference 0 (system default) is not persisted by Windows:
/// absent, or a string with no preference token, is the landed
/// state, while the sibling tokens merged in must still be
/// there. Any other preference must read back exactly, siblings
/// included; a token-only check called a sibling-erasing
/// override a success.
#[cfg_attr(not(windows), allow(dead_code))]
fn gpu_pref_readback_ok(pref: u32, merged: &str, back: Option<&str>) -> bool {
    let token_ok = match back.and_then(parse_gpu_pref_value) {
        Some(stored) => stored == pref,
        None => pref == 0,
    };
    if !token_ok {
        return false;
    }
    let back_tokens: Vec<&str> = back
        .unwrap_or("")
        .split(';')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    merged
        .split(';')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .filter(|t| {
            !t.split('=')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("GpuPreference")
        })
        .all(|sibling| back_tokens.contains(&sibling))
}

/// Is the stored value still the one this app last wrote?
/// Preference 0 reads back as absent/no-token (Windows does not
/// persist it), which is still ours, not a manual change:
/// treating it as manual made the snapshot record "absent" as
/// the original and lose the pre-AetherMode preference.
#[cfg_attr(not(windows), allow(dead_code))]
fn gpu_last_written_still_ours(last_written: &str, current: Option<&str>) -> bool {
    // The pref-0-absent rule lives in the core predicate, shared
    // with the snapshot rule below so the two cannot drift apart.
    gpu_pref_token_matches(last_written, current)
}

/// Stored preference to report from per-hive entries: when a
/// second hive is targeted it is the signed-in user's, and
/// Windows reads that copy for their apps, so an absent HKU
/// entry means no preference even if the admin's HKCU has one.
/// Falling through to HKCU claimed a pin the user's apps never
/// see.
#[cfg_attr(not(windows), allow(dead_code))]
fn gpu_readback_from_entries(entries: &[(String, String, Option<String>)]) -> Option<u32> {
    entries
        .last()
        .and_then(|(_, _, data)| data.as_deref().and_then(parse_gpu_pref_value))
}

/// Validate an enumerated scheme list before dedup/rollback
/// decisions trust it: a zero GUID, or the same GUID enumerated
/// twice under different names, means the enumeration cannot be
/// believed. Exact duplicates collapse to one entry, so a plan
/// is never counted twice against exactly-two.
#[cfg_attr(not(windows), allow(dead_code))]
fn validate_scheme_list(schemes: Vec<(String, String)>) -> Option<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (guid, name) in schemes {
        // Identity is the parsed GUID, canonicalized once: the
        // same plan spelled with different case or surrounding
        // whitespace must collapse as a duplicate (or reject the
        // list when the names differ), never slip past as two
        // plans for dedup/rollback decisions.
        let (d1, d2, d3, d4) = parse_guid_parts(&guid)?;
        if (d1, d2, d3, d4) == (0, 0, 0, [0; 8]) {
            return None;
        }
        let canonical = format!(
            "{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            d4[0], d4[1], d4[2], d4[3], d4[4], d4[5], d4[6], d4[7]
        );
        match out.iter().find(|(seen, _)| *seen == canonical) {
            Some((_, seen_name)) if *seen_name != name => return None,
            Some(_) => {}
            None => out.push((canonical, name)),
        }
    }
    Some(out)
}

/// Registry target sanity, checked before any wide-string FFI:
/// an embedded NUL would truncate the key/value name at the OS
/// boundary and silently read, write or delete a different
/// value than the one named. Empty key/value names (the root /
/// default value) are never this app's targets either.
#[cfg_attr(not(windows), allow(dead_code))]
fn reg_target_sane(key: &str, value: Option<&str>) -> bool {
    !key.is_empty()
        && !key.contains('\0')
        && value.is_none_or(|v| !v.is_empty() && !v.contains('\0'))
}

/// Decode one registry value exactly, or refuse it. A short
/// DWORD/QWORD, or an odd byte count for a UTF-16 string type,
/// is malformed data another tool left: zero-padding or
/// dropping the last byte would make the snapshot record a
/// value that never existed, and rollback would write that
/// invention back. String decoding strips exactly one NUL
/// terminator, so an embedded trailing NUL survives the round
/// trip, and multi-strings keep interior empty entries.
#[cfg_attr(not(windows), allow(dead_code))]
fn decode_reg_value(ty: u32, buf: &[u8]) -> Result<RegVal, u32> {
    const ERROR_INVALID_DATA: u32 = 13;
    let text = |b: &[u8]| -> Result<String, u32> {
        if !b.len().is_multiple_of(2) {
            return Err(ERROR_INVALID_DATA);
        }
        let u16s: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        // Strict, not lossy: an unpaired surrogate decoded with
        // replacement characters would make the snapshot record
        // data that never existed, and rollback would write that
        // invention back over the original value.
        let joined = String::from_utf16(&u16s).map_err(|_| ERROR_INVALID_DATA)?;
        Ok(joined.strip_suffix('\0').unwrap_or(&joined).to_string())
    };
    Ok(match ty {
        4 => {
            let bytes: [u8; 4] = buf.try_into().map_err(|_| ERROR_INVALID_DATA)?;
            RegVal::Dword(u32::from_le_bytes(bytes))
        }
        11 => {
            let bytes: [u8; 8] = buf.try_into().map_err(|_| ERROR_INVALID_DATA)?;
            RegVal::Qword(u64::from_le_bytes(bytes))
        }
        1 => RegVal::Str(text(buf)?),
        2 => RegVal::ExpandStr(text(buf)?),
        7 => {
            let joined = text(buf)?;
            // One terminator was stripped by text(); the second
            // ends the list. Interior empties are real entries.
            let body = joined.strip_suffix('\0').unwrap_or(&joined);
            if body.is_empty() {
                RegVal::MultiStr(Vec::new())
            } else {
                RegVal::MultiStr(body.split('\0').map(str::to_string).collect())
            }
        }
        3 => RegVal::Binary(buf.to_vec()),
        // Any other type (REG_NONE, REG_LINK, resource lists)
        // cannot be represented exactly, and restoring it as
        // REG_BINARY would change the value's type: refuse it
        // so snapshot/apply abort instead of overwriting it.
        _ => return Err(ERROR_INVALID_DATA),
    })
}

/// Rollback form of the DirectX global string: restore only
/// the SwapEffectUpgradeEnable flag this app set, preserving
/// sibling flags (Auto HDR, VRR) as they stand now. Writing
/// the captured string back whole erased sibling changes the
/// user made after apply, the same bug per-app pins fixed.
#[cfg_attr(not(windows), allow(dead_code))]
fn restore_directx_global(old: Option<&str>, current: Option<&str>) -> Option<String> {
    let flag = old.and_then(|text| parse_semicolon_token(text, "SwapEffectUpgradeEnable"));
    let mut out = String::new();
    let mut set = false;
    for token in current.unwrap_or("").split(';') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let key = token.split('=').next().unwrap_or("").trim();
        if key.eq_ignore_ascii_case("SwapEffectUpgradeEnable") {
            if !set {
                if let Some(value) = &flag {
                    out.push_str(&format!("SwapEffectUpgradeEnable={value};"));
                }
                set = true;
            }
        } else {
            out.push_str(token);
            out.push(';');
        }
    }
    if !set {
        if let Some(value) = &flag {
            out.push_str(&format!("SwapEffectUpgradeEnable={value};"));
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The only hive names this app will ever address. Anything else
/// fails closed: an unknown name must never fall back to HKCU,
/// which would silently read/write/delete the wrong user's values.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
enum HiveKind {
    CurrentUser,
    LocalMachine,
    /// HKEY_USERS\<SID>, SID validated so no path can be spliced in.
    UsersSid(String),
}

#[cfg_attr(not(windows), allow(dead_code))]
fn classify_hive(name: &str) -> Option<HiveKind> {
    if name.eq_ignore_ascii_case("HKCU") {
        Some(HiveKind::CurrentUser)
    } else if name.eq_ignore_ascii_case("HKLM") {
        Some(HiveKind::LocalMachine)
    } else if name
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("HKU\\"))
        && name.get(4..).is_some_and(is_plausible_sid)
    {
        Some(HiveKind::UsersSid(name[4..].to_string()))
    } else {
        None
    }
}

/// Expand the global DirectX string to every target hive, exactly
/// like per-app GPU preferences: it is a per-user setting, so when
/// this process runs as a different admin the HKCU copy alone never
/// reaches the signed-in user's games. The caller merges each copy
/// against that hive's current string (resolve_directx_write)
/// before snapshot/write, so sibling flags survive per hive.
#[cfg_attr(not(windows), allow(dead_code))]
fn expand_directx_global_writes(writes: Vec<RegWrite>, hives: &[String]) -> Vec<RegWrite> {
    let mut out = Vec::with_capacity(writes.len());
    for w in writes {
        if w.key.eq_ignore_ascii_case(GPU_PREF_KEY)
            && w.value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE)
            && hives.len() > 1
        {
            for hive in hives {
                let mut copy = w.clone();
                copy.hive = hive.clone().into();
                out.push(copy);
            }
        } else {
            out.push(w);
        }
    }
    out
}

/// Split the machine's plans into what duplicate cleanup may touch
/// and same-named plans it must not. Identity is the recorded
/// created GUID, never the display name: a plan named like a mode
/// plan that this app never recorded creating may be the user's
/// own, so it is excluded from keeper/deletion decisions entirely
/// (never adopted, overwritten, deleted, or recorded as created,
/// which would make rollback delete it) and reported back so the
/// apply can warn honestly that it remains. Recorded plans, the
/// fresh plan, protected built-ins (reported, never deleted) and
/// every non-mode-named plan (rollback retarget candidates) stay
/// in the cleanup input, so exactly-two still holds for the plans
/// this app actually created.
#[cfg_attr(not(windows), allow(dead_code))]
type PlanSchemes = Vec<(String, String)>;

#[cfg_attr(not(windows), allow(dead_code))]
fn dedup_input_schemes(
    schemes: &[(String, String)],
    recorded_guids: &[String],
    new_plan_guid: &str,
) -> (PlanSchemes, PlanSchemes) {
    let mode_named =
        |name: &str| name == Mode::Maximum.plan_name() || name == Mode::Efficient.plan_name();
    let mut input = Vec::new();
    let mut unrecorded = Vec::new();
    for scheme in schemes {
        let recorded = recorded_guids
            .iter()
            .any(|guid| guid.eq_ignore_ascii_case(&scheme.0));
        if mode_named(&scheme.1)
            && !recorded
            && !scheme.0.eq_ignore_ascii_case(new_plan_guid)
            && !is_protected_plan_guid(&scheme.0)
        {
            unrecorded.push(scheme.clone());
        } else {
            input.push(scheme.clone());
        }
    }
    (input, unrecorded)
}

/// Fold duplicate plans whose deletion failed back into the
/// snapshot's created list, so rollback (or a later apply) retries
/// them instead of orphaning them as unrecorded same-named plans.
/// Returns (created GUIDs, how many failed deletions could not be
/// recorded under the snapshot's 16-GUID cap and must be named).
#[cfg_attr(not(windows), allow(dead_code))]
fn merge_failed_plan_deletes(
    created_guids: &[String],
    failed_deletes: &[String],
) -> (Vec<String>, usize) {
    let mut out: Vec<String> = Vec::new();
    for guid in created_guids.iter().chain(failed_deletes.iter()) {
        if !out.iter().any(|seen| seen.eq_ignore_ascii_case(guid)) {
            out.push(guid.clone());
        }
    }
    let overflow = out.len().saturating_sub(16);
    out.truncate(16);
    (out, overflow)
}

/// One captured original: (original value, last value this app
/// wrote, original was REG_EXPAND_SZ). Legacy entries are a bare
/// string/null with no last-written proof.
#[cfg_attr(not(windows), allow(dead_code))]
fn original_entry(
    map: &serde_json::Map<String, serde_json::Value>,
    hive: &str,
    resolved: &str,
) -> Option<(Option<String>, Option<String>, bool)> {
    let keyed = format!(
        "{}|{}",
        hive.to_ascii_lowercase(),
        resolved.to_ascii_lowercase()
    );
    let value = map.get(&keyed).or_else(|| {
        hive.eq_ignore_ascii_case("HKCU")
            .then(|| map.get(&resolved.to_ascii_lowercase()))
            .flatten()
    })?;
    Some(match value {
        serde_json::Value::Object(obj) => (
            obj.get("original")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            obj.get("last_written")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            // The captured value's registry type: a REG_EXPAND_SZ
            // original restored as REG_SZ is not an exact restore.
            // Legacy entries carry no flag and read as REG_SZ.
            obj.get("original_expand")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        ),
        serde_json::Value::String(text) => (Some(text.clone()), None, false),
        _ => (None, None, false),
    })
}

fn save_gpu_pref_originals(map: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let text = serde_json::to_string(&serde_json::Value::Object(map.clone()))
        .map_err(|e| format!("GPU preference backup could not be saved: {e}"))?;
    write_atomic(&gpu_pref_originals_path(), &text)
        .map_err(|e| format!("GPU preference backup could not be saved: {e}"))
}

/// Capture the pre-AetherMode value in every target hive before the
/// first write. A read error is NOT absent: recording it as absent
/// would make rollback delete a value that existed. A persistence
/// failure aborts the write for the same reason.
#[cfg(windows)]
fn record_gpu_pref_original(resolved: &str) -> Result<(), String> {
    let _guard = gpu_originals_lock();
    let mut map = load_gpu_pref_originals();
    let mut changed = false;
    for hive in gpu_pref_target_hives() {
        if original_entry(&map, &hive, resolved).is_some() {
            continue;
        }
        #[cfg(windows)]
        let (old, old_expand) = match win::reg_read_ex(&hive, GPU_PREF_KEY, resolved) {
            Ok(Some(RegVal::Str(text))) => (serde_json::Value::String(text), false),
            Ok(Some(RegVal::ExpandStr(text))) => (serde_json::Value::String(text), true),
            Ok(None) => (serde_json::Value::Null, false),
            Ok(Some(_)) => {
                return Err(format!(
                    "GPU preference in {hive} holds a non-text value another tool wrote; nothing was written."
                ))
            }
            Err(e) => {
                return Err(format!(
                    "GPU preference in {hive} could not be read before writing (error {e}); nothing was written."
                ))
            }
        };
        #[cfg(not(windows))]
        let (old, old_expand) = (serde_json::Value::Null, false);
        let key = format!(
            "{}|{}",
            hive.to_ascii_lowercase(),
            resolved.to_ascii_lowercase()
        );
        map.insert(
            key,
            serde_json::json!({"original": old, "last_written": null, "original_expand": old_expand}),
        );
        changed = true;
    }
    if changed {
        save_gpu_pref_originals(&map)?;
    }
    Ok(())
}

/// Remember the exact merged string just written, so a later
/// snapshot can tell our value from a newer manual change.
#[cfg(windows)]
fn note_gpu_pref_written(hive: &str, resolved: &str, written: &str) -> Result<(), String> {
    let _guard = gpu_originals_lock();
    let mut map = load_gpu_pref_originals();
    let (original, _, original_expand) =
        original_entry(&map, hive, resolved).unwrap_or((None, None, false));
    let key = format!(
        "{}|{}",
        hive.to_ascii_lowercase(),
        resolved.to_ascii_lowercase()
    );
    map.insert(
        key,
        serde_json::json!({"original": original, "last_written": written, "original_expand": original_expand}),
    );
    save_gpu_pref_originals(&map)
}

/// The value a snapshot should record for a GPU preference write:
/// the captured original while the stored value is still ours, the
/// current value when the user changed it since, else the current
/// registry value. Read errors propagate, never read as absent.
#[cfg(windows)]
fn snapshot_old_value(w: &RegWrite) -> Result<Option<RegVal>, u32> {
    if w.key.eq_ignore_ascii_case(GPU_PREF_KEY)
        && !w.value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE)
    {
        let map = load_gpu_pref_originals();
        if let Some((original, last_written, original_expand)) =
            original_entry(&map, &w.hive, &w.value)
        {
            let (current, current_expand) = match win::reg_read_ex(&w.hive, &w.key, &w.value)? {
                Some(RegVal::Str(text)) => (Some(text), false),
                Some(RegVal::ExpandStr(text)) => (Some(text), true),
                None => (None, false),
                Some(_) => return Err(13),
            };
            // The core snapshot rule, pref-0-absent included: one
            // implementation, so the tested rule is the shipped one.
            let snapshot = gpu_original_to_snapshot(
                original.as_deref(),
                last_written.as_deref(),
                current.as_deref(),
            );
            // Type follows the branch the snapshot text came from,
            // so a REG_EXPAND_SZ original stays expandable even
            // when original and current hold identical text.
            let expand = snapshot_expand_type(
                original.as_deref(),
                last_written.as_deref(),
                current.as_deref(),
                original_expand,
                current_expand,
            );
            return Ok(snapshot.map(|text| {
                if expand {
                    RegVal::ExpandStr(text)
                } else {
                    RegVal::Str(text)
                }
            }));
        }
    }
    win::reg_read_ex(&w.hive, &w.key, &w.value)
}

/// Write one GPU preference value into every target hive, merging
/// with sibling tokens already stored, and read each back.
/// Returns the hives written. A hive that refuses is named in the
/// error: partial success must never read as success, because the
/// hive that failed may be the signed-in user's — the one Windows
/// actually reads for their apps.
/// Write one GPU preference into one hive, merging sibling
/// tokens, and read it back. A read error before the write aborts:
/// merging against a guessed-absent value would erase siblings.
#[cfg(windows)]
pub fn write_gpu_pref_one_hive(hive: &str, resolved: &str, pref: u32) -> Result<(), String> {
    let (current, current_expand) = match win::reg_read_ex(hive, GPU_PREF_KEY, resolved) {
        Ok(Some(RegVal::Str(text))) => (Some(text), false),
        Ok(Some(RegVal::ExpandStr(text))) => (Some(text), true),
        Ok(None) => (None, false),
        Ok(Some(_)) => {
            return Err(format!(
                "GPU preference in {hive} holds a non-text value another tool wrote; nothing was written there."
            ))
        }
        Err(e) => {
            return Err(format!(
                "GPU preference in {hive} could not be read before writing (error {e}); nothing was written there."
            ))
        }
    };
    let merged = merge_gpu_pref_value(current.as_deref(), pref);
    // Keep the value's own registry type: rewriting a
    // REG_EXPAND_SZ preference as REG_SZ changes what Windows
    // does with any %VAR% sibling content.
    let merged_val = if current_expand {
        RegVal::ExpandStr(merged.clone())
    } else {
        RegVal::Str(merged.clone())
    };
    win::reg_write(hive, GPU_PREF_KEY, resolved, &merged_val)
        .map_err(|e| format!("Windows refused the GPU preference in {hive} (error {e})."))?;
    // Read back with errors distinguished: preference 0 is not
    // persisted by Windows, so absent proves it landed, while
    // an unreadable value proves nothing.
    let back = match win::reg_read_ex(hive, GPU_PREF_KEY, resolved) {
        Ok(Some(RegVal::Str(text))) | Ok(Some(RegVal::ExpandStr(text))) => Some(text),
        Ok(None) => None,
        Ok(Some(_)) => {
            return Err(format!(
                "GPU preference in {hive} holds a non-text value after writing; something is overriding it."
            ))
        }
        Err(e) => {
            return Err(format!(
                "GPU preference in {hive} could not be read back after writing (error {e}); it may not be set."
            ))
        }
    };
    if !gpu_pref_readback_ok(pref, &merged, back.as_deref()) {
        return Err(format!(
            "GPU preference wrote {pref} in {hive} but read back {}; something is overriding it.",
            back.as_deref().unwrap_or("(absent)")
        ));
    }
    note_gpu_pref_written(hive, resolved, &merged)
}

#[cfg(windows)]
pub fn write_gpu_pref_all_hives(resolved: &str, pref: u32) -> Result<Vec<String>, String> {
    record_gpu_pref_original(resolved)?;
    let hives = gpu_pref_target_hives();
    for hive in &hives {
        write_gpu_pref_one_hive(hive, resolved, pref)?;
    }
    Ok(hives)
}

/// Write one added app's GPU preference NOW (no mode apply needed)
/// and read it back. Returns (resolved exe path, preference value
/// written). This is the fix for "added Discord, nothing
/// happened": the preference used to wait for Save + a full mode
/// apply, and Smart in Efficient plugged in resolves to system
/// default, which looked like a dead feature.
pub fn write_gpu_app_now(
    app: &GpuApp,
    mode: Mode,
    on_ac: Option<bool>,
    hybrid: bool,
    has_discrete: bool,
) -> Result<(String, u32), String> {
    let resolved = resolve_gpu_app_path(&app.path);
    if !is_exe_path(&resolved) {
        return Err(format!(
            "{} is not a program (.exe) at {resolved}, so no GPU preference was written.",
            app.display_name()
        ));
    }
    if !std::path::Path::new(&resolved).is_file() {
        return Err(format!(
            "{} was not found at {resolved}.",
            app.display_name()
        ));
    }
    let pref = app_gpu_pref(app.preference, mode, on_ac, hybrid, has_discrete)
        .ok_or_else(|| "This machine has one GPU, so there is nothing to choose.".to_string())?;
    #[cfg(windows)]
    {
        let hives = write_gpu_pref_all_hives(&resolved, pref)?;
        // Written, but not proven to be in the signed-in user's
        // hive: that is a warning, never silent success. The
        // write itself is idempotent, so retrying is harmless.
        if let Some(warning) = gpu_pref_hive_warning() {
            return Err(format!(
                "{} preference {pref} was written to {} for {resolved}, but {warning}.",
                app.display_name(),
                hives.join(", ")
            ));
        }
        Ok((resolved, pref))
    }
    #[cfg(not(windows))]
    {
        let _ = pref;
        Err("GPU preferences need Windows.".into())
    }
}

/// Raw stored preference string per target hive, for diagnostics:
/// (hive, value name, data or None when absent).
pub fn gpu_app_raw_entries(path: &str) -> Vec<(String, String, Option<String>)> {
    let resolved = resolve_gpu_app_path(path);
    gpu_pref_target_hives()
        .into_iter()
        .map(|hive| {
            #[cfg(windows)]
            let data = match win::reg_read(&hive, GPU_PREF_KEY, &resolved) {
                Some(RegVal::Str(s)) | Some(RegVal::ExpandStr(s)) => Some(s),
                Some(other) => Some(format!("{other:?}")),
                None => None,
            };
            #[cfg(not(windows))]
            let data = None;
            (hive, resolved.clone(), data)
        })
        .collect()
}

/// Current stored preference for an added app: the signed-in
/// user's hive wins when it differs (that is the copy Windows
/// reads for their apps), else HKCU. None = no entry.
pub fn gpu_app_readback(path: &str) -> Option<u32> {
    gpu_readback_from_entries(&gpu_app_raw_entries(path))
}

/// Clear an added app's preference from every target hive:
/// restore the captured original when there is one, else strip
/// only the GpuPreference token so sibling tokens (Auto HDR, flip
/// model) survive. The original capture is dropped only after
/// every hive is proven clear: a value left behind (non-text
/// value, a newer manual preference, a write that does not read
/// back, or an unidentifiable signed-in user whose hive may
/// still hold it) is an error naming the hive, and the capture
/// stays so a later clear/rollback still knows the original.
#[cfg_attr(not(windows), allow(unreachable_code))]
pub fn clear_gpu_app_pref(path: &str) -> Result<(), String> {
    // Non-Windows cleared nothing yet still dropped the captured
    // original and reported success. Refuse, capture kept.
    #[cfg(not(windows))]
    {
        let _ = path;
        return Err("GPU preferences need Windows.".into());
    }
    let resolved = resolve_gpu_app_path(path);
    #[cfg(windows)]
    {
        let map = load_gpu_pref_originals();
        let mut left: Vec<String> = Vec::new();
        for hive in gpu_pref_target_hives() {
            let (current_now, current_expand) =
                match win::reg_read_ex(&hive, GPU_PREF_KEY, &resolved) {
                    Ok(Some(RegVal::Str(text))) => (Some(text), false),
                    Ok(Some(RegVal::ExpandStr(text))) => (Some(text), true),
                    Ok(None) => (None, false),
                    Ok(Some(_)) => {
                        left.push(format!("{hive} holds a non-text value another tool wrote"));
                        continue;
                    }
                    Err(e) => {
                        return Err(format!(
                        "GPU preference in {hive} could not be read (error {e}); it was left as is."
                    ))
                    }
                };
            let mut restore_expand = current_expand;
            let restore = match original_entry(&map, &hive, &resolved) {
                // A newer manual change wins over the captured
                // original, same rule as snapshot rollback. When
                // that change still carries a preference it is
                // left in place and reported, never silently
                // claimed cleared; absent, or siblings only, means
                // no preference remains there.
                Some((_, Some(last), _))
                    if !gpu_last_written_still_ours(&last, current_now.as_deref()) =>
                {
                    if current_now
                        .as_deref()
                        .and_then(parse_gpu_pref_value)
                        .is_some()
                    {
                        left.push(format!(
                            "{hive} was changed since AetherMode wrote it, so the newer preference was left in place"
                        ));
                    }
                    continue;
                }
                // Restore only the preference token; sibling tokens
                // changed since apply (Auto HDR etc.) stay.
                Some((original, _, original_expand)) => {
                    restore_expand =
                        restore_expand_type(original.is_some(), original_expand, current_expand);
                    gpu_pref_restore_value(original.as_deref(), current_now.as_deref())
                }
                None => strip_gpu_pref_value(current_now.as_deref()),
            };
            let rc = match &restore {
                Some(text) => win::reg_write(
                    &hive,
                    GPU_PREF_KEY,
                    &resolved,
                    &if restore_expand {
                        RegVal::ExpandStr(text.clone())
                    } else {
                        RegVal::Str(text.clone())
                    },
                ),
                None => win::reg_delete_value(&hive, GPU_PREF_KEY, &resolved),
            };
            rc.map_err(|e| {
                format!("Windows refused to clear the GPU preference in {hive} (error {e}).")
            })?;
            // Read back: a write Windows accepted but something
            // overrode is a value left behind, not a clear.
            let back = match win::reg_read_ex(&hive, GPU_PREF_KEY, &resolved) {
                Ok(Some(RegVal::Str(text))) | Ok(Some(RegVal::ExpandStr(text))) => Some(text),
                Ok(None) => None,
                Ok(Some(_)) => {
                    left.push(format!("{hive} holds a non-text value after clearing"));
                    continue;
                }
                Err(e) => {
                    return Err(format!(
                        "GPU preference in {hive} could not be read back after clearing (error {e}); it may still be set."
                    ))
                }
            };
            // Preference 0 in the restored original is not
            // persisted by Windows, so absent/no-token with the
            // sibling tokens present is the restored state, not
            // a value left behind.
            let restored = match &restore {
                None => back.is_none(),
                Some(text) => gpu_pref_readback_ok(
                    parse_gpu_pref_value(text).unwrap_or(0),
                    text,
                    back.as_deref(),
                ),
            };
            if !restored {
                left.push(format!(
                    "{hive} still holds {} after clearing",
                    back.as_deref().unwrap_or("(absent)")
                ));
            }
        }
        if !left.is_empty() {
            return Err(format!(
                "GPU preference was not fully cleared: {}. The captured original was kept.",
                left.join("; ")
            ));
        }
        if let Some(warning) = gpu_pref_hive_warning() {
            return Err(format!(
                "GPU preference was cleared from the known hive(s), but {warning}, so it may still be set there. The captured original was kept."
            ));
        }
    }
    #[cfg(windows)]
    {
        let _guard = gpu_originals_lock();
        let mut map = load_gpu_pref_originals();
        let mut changed = map.remove(&resolved.to_ascii_lowercase()).is_some();
        for hive in gpu_pref_target_hives() {
            let key = format!(
                "{}|{}",
                hive.to_ascii_lowercase(),
                resolved.to_ascii_lowercase()
            );
            changed |= map.remove(&key).is_some();
        }
        if changed {
            save_gpu_pref_originals(&map)?;
        }
    }
    Ok(())
}

/// Full proof lines for one added app, for the Live log and the
/// diagnostic report: stored vs resolved path, every target hive
/// with the exact registry value name and data read back, running
/// process paths, and the adapter verdict from passive counters.
/// A paste of these lines shows exactly where the chain breaks.
pub fn gpu_app_diagnostic_lines(app: &GpuApp) -> Vec<String> {
    let resolved = resolve_gpu_app_path(&app.path);
    let mut lines = vec![format!(
        "GPU app {}: stored path {}, resolved path {}, choice {}",
        app.display_name(),
        app.path,
        resolved,
        match app.preference {
            1 => "Discrete",
            2 => "Integrated",
            3 => "Default",
            _ => "Smart",
        }
    )];
    for (hive, name, data) in gpu_app_raw_entries(&app.path) {
        lines.push(format!(
            "GPU app {}: {hive}\\{GPU_PREF_KEY} value \"{name}\" = {}",
            app.display_name(),
            data.as_deref().unwrap_or("(absent)")
        ));
    }
    #[cfg(windows)]
    {
        let procs = win::app_processes(std::path::Path::new(&resolved));
        if procs.is_empty() {
            lines.push(format!(
                "GPU app {}: not running (preference applies at next launch)",
                app.display_name()
            ));
        } else {
            for (pid, image) in &procs {
                lines.push(format!(
                    "GPU app {}: running pid {pid} image {image}",
                    app.display_name()
                ));
            }
            let pids: Vec<u32> = procs.iter().map(|(pid, _)| *pid).collect();
            lines.push(format!(
                "GPU app {}: running on {}",
                app.display_name(),
                win::app_gpu_verdict_now(&pids).label()
            ));
        }
        if win::is_electron_app(std::path::Path::new(&resolved)) {
            lines.push(format!(
                "GPU app {}: Electron/Chromium app; hardware acceleration must be ON inside the app or no GPU is used at all",
                app.display_name()
            ));
        }
    }
    lines
}

/// Adapter verdict label for the card: "Running on: Discrete".
/// Cached briefly by the caller; passive counters, no GPU wake.
pub fn gpu_app_running_verdict(path: &str) -> AppGpuVerdict {
    #[cfg(windows)]
    {
        let resolved = resolve_gpu_app_path(path);
        let procs = win::app_processes(std::path::Path::new(&resolved));
        let pids: Vec<u32> = procs.iter().map(|(pid, _)| *pid).collect();
        win::app_gpu_verdict_now(&pids)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        AppGpuVerdict::Unknown
    }
}

/// Single-instance mutex outcome. Failing to create the mutex at
/// all (access denied beside a copy running as another admin, for
/// example) used to fail open and let two copies run and apply at
/// once; now ownership must be proven, and a wait-launch retries
/// until its deadline before standing down.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MutexDecision {
    Own,
    AlreadyRunning,
    Retry,
}

#[cfg(any(windows, test))]
fn mutex_decision(
    handle_null: bool,
    last_error: u32,
    wait_launch: bool,
    deadline_passed: bool,
) -> MutexDecision {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    if !handle_null && last_error != ERROR_ALREADY_EXISTS {
        return MutexDecision::Own;
    }
    if wait_launch && !deadline_passed {
        MutexDecision::Retry
    } else {
        MutexDecision::AlreadyRunning
    }
}

// ============================ non-Windows stub ============================
#[cfg(not(windows))]
pub fn detect_with_config(_cfg: &Config) -> Hardware {
    Hardware {
        manufacturer: "Unknown".into(),
        model: "Unknown laptop".into(),
        cpu: std::env::consts::ARCH.into(),
        notes: vec!["Detection and applying modes need Windows. This build is for logic tests and UI proof.".into()],
        ..Default::default()
    }
}

#[cfg(not(windows))]
pub fn apply(
    mode: Mode,
    _cfg: &Config,
    _hw: &Hardware,
    progress: &mut dyn FnMut(String, f32),
) -> Report {
    progress("Windows required".into(), 1.0);
    Report {
        mode: mode.label().into(),
        steps: vec![Step {
            name: "Apply".into(),
            ok: false,
            detail: "Not Windows: nothing changed.".into(),
            summary: false,
        }],
        finished_at: now_string(),
        ..Default::default()
    }
}

/// Fresh AC/DC read for an immediate decision (GPU Smart choice):
/// the cached hardware record can predate an unplug while sensor
/// polling was paused on another page.
#[cfg(not(windows))]
pub fn power_source_now() -> Option<bool> {
    None
}

/// Live sensors for the instrument strip. Non-Windows: CPU load and RAM
/// from /proc (real readings for logic/UI proof); GPU fields stay honestly empty, and no GPU is ever polled.
#[cfg(not(windows))]
pub fn read_sensors(_gpu_poll_allowed: bool) -> Sensors {
    let mut s = Sensors {
        cpu_load_percent: linux_cpu_load(),
        ..Default::default()
    };
    if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
        let get = |key: &str| -> Option<f64> {
            text.lines()
                .find(|l| l.starts_with(key))?
                .split_whitespace()
                .nth(1)?
                .parse::<f64>()
                .ok()
        };
        if let (Some(total_kb), Some(avail_kb)) = (get("MemTotal:"), get("MemAvailable:")) {
            if total_kb > 0.0 {
                let used_kb = (total_kb - avail_kb).max(0.0);
                s.ram_used_percent = Some(((used_kb / total_kb) * 100.0) as f32);
                s.ram_used_gb = Some((used_kb / 1_048_576.0) as f32);
                s.ram_total_gb = Some((total_kb / 1_048_576.0) as f32);
            }
        }
    }
    s
}

#[cfg(not(windows))]
fn linux_cpu_times() -> Option<(u64, u64, u64)> {
    // /proc/stat cpu line: user nice system idle iowait irq softirq ...
    // Map to the (idle, kernel, user) shape cpu_load_from_times expects:
    // kernel includes idle, matching GetSystemTimes semantics.
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let line = text.lines().next()?;
    let v: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|x| x.parse::<u64>().ok())
        .collect();
    if v.len() < 5 {
        return None;
    }
    let idle = v[3] + v[4];
    let user = v[0] + v[1];
    let kernel = v[2] + idle + v.get(5).copied().unwrap_or(0) + v.get(6).copied().unwrap_or(0);
    Some((idle, kernel, user))
}

#[cfg(not(windows))]
fn linux_cpu_load() -> Option<f32> {
    use std::sync::{Mutex, OnceLock};
    type PrevTimes = Mutex<Option<(std::time::Instant, (u64, u64, u64))>>;
    static PREV: OnceLock<PrevTimes> = OnceLock::new();
    let cell = PREV.get_or_init(|| Mutex::new(None));
    let now = linux_cpu_times()?;
    if let Ok(mut guard) = cell.lock() {
        if let Some((at, prev)) = *guard {
            if at.elapsed() <= std::time::Duration::from_secs(15) {
                if let Some(load) = cpu_load_from_times(prev, now) {
                    *guard = Some((std::time::Instant::now(), now));
                    return Some(load);
                }
            }
        }
        *guard = Some((std::time::Instant::now(), now));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    let later = linux_cpu_times()?;
    if let Ok(mut guard) = cell.lock() {
        *guard = Some((std::time::Instant::now(), later));
    }
    cpu_load_from_times(now, later)
}

#[cfg(not(windows))]
pub fn drift_check(_mode: Mode, _cfg: &Config) -> Vec<String> {
    vec!["Drift check needs Windows.".into()]
}

#[cfg(not(windows))]
pub fn current_mode(_cfg: &Config, _kind: ChassisKind) -> CurrentMode {
    CurrentMode::Unknown
}

#[cfg(not(windows))]
pub fn rollback_last() -> Result<String, String> {
    Err("Rollback needs Windows.".into())
}

#[cfg(not(windows))]
pub fn relaunch_elevated() -> Result<(), String> {
    Err("Elevation needs Windows.".into())
}

#[cfg(not(windows))]
pub fn already_running() -> bool {
    false
}

/// Round the window corners after creation. Flat design: no backdrop,
/// the window is opaque. Returns the hwnd (0 when unavailable).
#[cfg(not(windows))]
pub fn init_window(_hwnd: isize) -> isize {
    0
}

/// Match the native title bar to the app theme.
#[cfg(not(windows))]
pub fn set_titlebar_theme(_hwnd: isize, _dark: bool) {}

/// The Windows app mode for this user: Some(true) when apps use the
/// light theme, Some(false) for dark, None when it cannot be read.
/// Read-only: this app never writes the Windows theme values.
#[cfg(not(windows))]
pub fn system_apps_use_light_theme() -> Option<bool> {
    None
}

/// The Windows Animation effects switch for this user: Some(true)
/// when client-area animations are enabled, Some(false) when the
/// user turned them off, None when it cannot be read. Read-only:
/// this app never writes the Windows accessibility values.
#[cfg(not(windows))]
pub fn system_animations_enabled() -> Option<bool> {
    None
}

// ============================ Windows ============================
#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Security::*;
    use windows_sys::Win32::System::LibraryLoader::*;
    use windows_sys::Win32::System::Power::*;
    use windows_sys::Win32::System::ProcessStatus::*;
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::System::SystemInformation::*;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    #[repr(C)]
    pub struct Guid {
        pub d1: u32,
        pub d2: u16,
        pub d3: u16,
        pub d4: [u8; 8],
    }
    impl Guid {
        /// Strict parse via core::parse_guid_parts; malformed input yields
        /// the zero GUID instead of panicking. Only for GUID
        /// constants this app itself names: anything read from a
        /// snapshot or report goes through parse_checked, so a
        /// malformed value can never become a zero-GUID delete,
        /// activate or write target.
        pub fn parse(s: &str) -> Guid {
            Guid::parse_checked(s).unwrap_or(Guid {
                d1: 0,
                d2: 0,
                d3: 0,
                d4: [0; 8],
            })
        }

        pub fn parse_checked(s: &str) -> Option<Guid> {
            let (d1, d2, d3, d4) = parse_guid_parts(s)?;
            let guid = Guid { d1, d2, d3, d4 };
            (!guid.is_zero()).then_some(guid)
        }

        pub fn is_zero(&self) -> bool {
            self.d1 == 0 && self.d2 == 0 && self.d3 == 0 && self.d4 == [0; 8]
        }
    }
    impl std::fmt::Display for Guid {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                self.d1,
                self.d2,
                self.d3,
                self.d4[0],
                self.d4[1],
                self.d4[2],
                self.d4[3],
                self.d4[4],
                self.d4[5],
                self.d4[6],
                self.d4[7]
            )
        }
    }

    #[link(name = "powrprof")]
    extern "system" {
        fn PowerGetActiveScheme(root: *mut std::ffi::c_void, scheme: *mut *mut Guid) -> u32;
        fn PowerSetActiveScheme(root: *mut std::ffi::c_void, scheme: *const Guid) -> u32;
        fn PowerDuplicateScheme(
            root: *mut std::ffi::c_void,
            src: *const Guid,
            dst: *mut *mut Guid,
        ) -> u32;
        fn PowerDeleteScheme(root: *mut std::ffi::c_void, scheme: *const Guid) -> u32;
        fn PowerWriteACValueIndex(
            root: *mut std::ffi::c_void,
            scheme: *const Guid,
            sub: *const Guid,
            setting: *const Guid,
            value: u32,
        ) -> u32;
        fn PowerWriteDCValueIndex(
            root: *mut std::ffi::c_void,
            scheme: *const Guid,
            sub: *const Guid,
            setting: *const Guid,
            value: u32,
        ) -> u32;
        fn PowerReadACValueIndex(
            root: *mut std::ffi::c_void,
            scheme: *const Guid,
            sub: *const Guid,
            setting: *const Guid,
            value: *mut u32,
        ) -> u32;
        fn PowerReadDCValueIndex(
            root: *mut std::ffi::c_void,
            scheme: *const Guid,
            sub: *const Guid,
            setting: *const Guid,
            value: *mut u32,
        ) -> u32;
        fn PowerWriteFriendlyName(
            root: *mut std::ffi::c_void,
            scheme: *const Guid,
            sub: *const Guid,
            setting: *const Guid,
            name: *const u8,
            bytes: u32,
        ) -> u32;
        fn PowerReadFriendlyName(
            root: *mut std::ffi::c_void,
            scheme: *const Guid,
            sub: *const Guid,
            setting: *const Guid,
            name: *mut u8,
            bytes: *mut u32,
        ) -> u32;
        fn PowerEnumerate(
            root: *mut std::ffi::c_void,
            scheme: *const Guid,
            sub: *const Guid,
            accessor: u32,
            index: u32,
            buffer: *mut u8,
            bytes: *mut u32,
        ) -> u32;
    }
    const ACCESS_SCHEME: u32 = 16;
    const SUB_PROCESSOR_GUID: &str = "54533251-82be-4824-96c1-47b60b740d00";

    // ---------- registry helpers ----------
    /// (root, subkey) for a hive name, or None for a name this app
    /// does not address. "HKU\<SID>" addresses the signed-in
    /// user's hive when this process runs as a different admin:
    /// HKCU would be that admin's hive and a per-app GPU
    /// preference written there never reaches the signed-in user's
    /// apps. Unknown names fail closed (see classify_hive): they
    /// must never fall back to HKCU and touch the wrong user.
    fn reg_root_key<'a>(
        hive_name: &'a str,
        key: &'a str,
    ) -> Option<(HKEY, std::borrow::Cow<'a, str>)> {
        match classify_hive(hive_name)? {
            HiveKind::CurrentUser => Some((HKEY_CURRENT_USER, std::borrow::Cow::Borrowed(key))),
            HiveKind::LocalMachine => Some((HKEY_LOCAL_MACHINE, std::borrow::Cow::Borrowed(key))),
            HiveKind::UsersSid(sid) => {
                Some((HKEY_USERS, std::borrow::Cow::Owned(format!("{sid}\\{key}"))))
            }
        }
    }

    const ERROR_FILE_NOT_FOUND: u32 = 2;
    const ERROR_PATH_NOT_FOUND: u32 = 3;
    const ERROR_MORE_DATA: u32 = 234;
    const ERROR_INVALID_PARAMETER: u32 = 87;

    /// Read a value distinguishing "absent" (Ok(None)) from a real error
    /// (Err(code)). The snapshot path must never confuse the two: treating
    /// an unreadable value as absent would make rollback delete it.
    pub fn reg_read_ex(hive_name: &str, key: &str, value: &str) -> Result<Option<RegVal>, u32> {
        if !reg_target_sane(key, Some(value)) {
            return Err(ERROR_INVALID_PARAMETER);
        }
        let Some((root, subkey)) = reg_root_key(hive_name, key) else {
            return Err(ERROR_INVALID_PARAMETER);
        };
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            let rc = RegOpenKeyExW(root, wide(&subkey).as_ptr(), 0, KEY_READ, &mut h);
            if rc == ERROR_FILE_NOT_FOUND || rc == ERROR_PATH_NOT_FOUND {
                return Ok(None);
            }
            if rc != 0 {
                return Err(rc);
            }
            let wv = wide(value);
            let mut ty: u32 = 0;
            let mut len: u32 = 0;
            let rc = RegQueryValueExW(
                h,
                wv.as_ptr(),
                std::ptr::null_mut(),
                &mut ty,
                std::ptr::null_mut(),
                &mut len,
            );
            if rc == ERROR_FILE_NOT_FOUND {
                RegCloseKey(h);
                return Ok(None);
            }
            if rc != 0 {
                RegCloseKey(h);
                return Err(rc);
            }
            // Grow-retry, bounded: the value may keep growing
            // between calls, and one retry then read a stale
            // length as a real error. At least one byte: an
            // empty Vec's pointer is an alignment address, never
            // handed to the OS.
            let mut buf: Vec<u8> = Vec::new();
            let mut rc = ERROR_MORE_DATA;
            for _ in 0..4 {
                if len > 1_048_576 {
                    RegCloseKey(h);
                    return Err(ERROR_MORE_DATA);
                }
                buf = vec![0u8; (len as usize).max(1)];
                let mut capacity = len;
                rc = RegQueryValueExW(
                    h,
                    wv.as_ptr(),
                    std::ptr::null_mut(),
                    &mut ty,
                    buf.as_mut_ptr(),
                    &mut capacity,
                );
                len = capacity;
                if rc != ERROR_MORE_DATA {
                    break;
                }
            }
            RegCloseKey(h);
            if rc != 0 {
                return Err(rc);
            }
            if len as usize > buf.len() {
                return Err(ERROR_MORE_DATA);
            }
            buf.truncate(len as usize);
            decode_reg_value(ty, &buf).map(Some)
        }
    }

    pub fn reg_read(hive_name: &str, key: &str, value: &str) -> Option<RegVal> {
        reg_read_ex(hive_name, key, value).ok().flatten()
    }

    pub fn reg_read_string(hive_name: &str, key: &str, value: &str) -> Option<String> {
        match reg_read(hive_name, key, value) {
            Some(RegVal::Str(s)) | Some(RegVal::ExpandStr(s)) if !s.trim().is_empty() => Some(s),
            Some(RegVal::Dword(d)) => Some(d.to_string()),
            Some(RegVal::Qword(q)) => Some(q.to_string()),
            _ => None,
        }
    }

    /// Whether a registry key exists: Some(true) present,
    /// Some(false) absent, None unreadable. Some Windows states
    /// are signalled by a key existing, with no value to read.
    pub fn reg_key_state(hive_name: &str, key: &str) -> Option<bool> {
        if !reg_target_sane(key, None) {
            return None;
        }
        let (root, subkey) = reg_root_key(hive_name, key)?;
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            let rc = RegOpenKeyExW(root, wide(&subkey).as_ptr(), 0, KEY_READ, &mut h);
            match rc {
                0 => {
                    RegCloseKey(h);
                    Some(true)
                }
                ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Some(false),
                _ => None,
            }
        }
    }

    /// Pending-restart markers, read-only. Windows Update and
    /// component servicing signal with a key that exists; pending
    /// file renames are a multi-string value under Session
    /// Manager (the second value counts too). A found marker is
    /// reported even if another marker is unreadable; no marker
    /// found plus an unreadable one stays unknown (None), never
    /// a guessed "no restart pending".
    pub fn restart_pending_reasons() -> Option<Vec<String>> {
        let mut reasons = Vec::new();
        let mut unknown = false;
        for (key, code) in [
            (
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
                "windows-update",
            ),
            (
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
                "component-servicing",
            ),
        ] {
            match reg_key_state("HKLM", key) {
                Some(true) => reasons.push(code.to_string()),
                Some(false) => {}
                None => unknown = true,
            }
        }
        let mut rename_queued = false;
        for value in [
            "PendingFileRenameOperations",
            "PendingFileRenameOperations2",
        ] {
            match reg_read_ex(
                "HKLM",
                r"SYSTEM\CurrentControlSet\Control\Session Manager",
                value,
            ) {
                Ok(Some(RegVal::MultiStr(parts))) if parts.iter().any(|p| !p.is_empty()) => {
                    rename_queued = true;
                }
                Ok(Some(RegVal::MultiStr(_))) | Ok(None) => {}
                Ok(Some(_)) | Err(_) => unknown = true,
            }
        }
        if rename_queued {
            reasons.push("pending-file-rename".to_string());
        }
        if reasons.is_empty() && unknown {
            None
        } else {
            Some(reasons)
        }
    }

    pub fn reg_write(hive_name: &str, key: &str, value: &str, val: &RegVal) -> Result<(), u32> {
        if !reg_target_sane(key, Some(value)) {
            return Err(ERROR_INVALID_PARAMETER);
        }
        // A multi-string entry holding a NUL would silently
        // become two entries on write; refuse it instead.
        if let RegVal::MultiStr(parts) = val {
            if parts.iter().any(|part| part.contains('\0')) {
                return Err(ERROR_INVALID_PARAMETER);
            }
        }
        let Some((root, subkey)) = reg_root_key(hive_name, key) else {
            return Err(ERROR_INVALID_PARAMETER);
        };
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            let mut disp: u32 = 0;
            let rc = RegCreateKeyExW(
                root,
                wide(&subkey).as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_WRITE,
                std::ptr::null(),
                &mut h,
                &mut disp,
            );
            if rc != 0 {
                return Err(rc);
            }
            let wide_bytes =
                |s: &str| -> Vec<u8> { wide(s).iter().flat_map(|c| c.to_le_bytes()).collect() };
            let (ty, bytes): (u32, Vec<u8>) = match val {
                RegVal::Dword(d) => (4, d.to_le_bytes().to_vec()),
                RegVal::Qword(q) => (11, q.to_le_bytes().to_vec()),
                RegVal::Str(s) => (1, wide_bytes(s)),
                RegVal::ExpandStr(s) => (2, wide_bytes(s)),
                RegVal::MultiStr(parts) => {
                    let mut joined = parts.join("\0");
                    joined.push('\0');
                    (7, wide_bytes(&joined))
                }
                RegVal::Binary(b) => (3, b.clone()),
            };
            // An empty buffer's pointer is an alignment address, not a valid
            // pointer: hand the API a real byte with length 0 instead.
            static EMPTY: u8 = 0;
            let ptr = if bytes.is_empty() {
                &EMPTY as *const u8
            } else {
                bytes.as_ptr()
            };
            let Ok(byte_len) = u32::try_from(bytes.len()) else {
                RegCloseKey(h);
                return Err(ERROR_INVALID_PARAMETER);
            };
            let rc = RegSetValueExW(h, wide(value).as_ptr(), 0, ty, ptr, byte_len);
            RegCloseKey(h);
            if rc == 0 {
                Ok(())
            } else {
                Err(rc)
            }
        }
    }

    pub fn reg_delete_value(hive_name: &str, key: &str, value: &str) -> Result<(), u32> {
        if !reg_target_sane(key, Some(value)) {
            return Err(ERROR_INVALID_PARAMETER);
        }
        let Some((root, subkey)) = reg_root_key(hive_name, key) else {
            return Err(ERROR_INVALID_PARAMETER);
        };
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            let rc = RegOpenKeyExW(root, wide(&subkey).as_ptr(), 0, KEY_WRITE, &mut h);
            if rc == ERROR_FILE_NOT_FOUND || rc == ERROR_PATH_NOT_FOUND {
                return Ok(()); // key absent = value absent
            }
            if rc != 0 {
                return Err(rc);
            }
            let rc = RegDeleteValueW(h, wide(value).as_ptr());
            RegCloseKey(h);
            if rc == 0 || rc == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(rc)
            }
        }
    }

    pub fn reg_subkeys(hive_name: &str, key: &str) -> Vec<String> {
        let mut out = Vec::new();
        if !reg_target_sane(key, None) {
            return out;
        }
        let Some((root, subkey)) = reg_root_key(hive_name, key) else {
            return out;
        };
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(root, wide(&subkey).as_ptr(), 0, KEY_READ, &mut h) != 0 {
                return out;
            }
            for i in 0..4096u32 {
                let mut buf = [0u16; 256];
                let mut len = buf.len() as u32;
                let rc = RegEnumKeyExW(
                    h,
                    i,
                    buf.as_mut_ptr(),
                    &mut len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if rc != 0 {
                    // ERROR_NO_MORE_ITEMS is the clean end. Any
                    // other failure (or the cap) means the
                    // list is partial, and a partial list claimed
                    // complete misleads GPU/HDR detection: report
                    // nothing rather than a truncated truth.
                    if rc != 259 {
                        out.clear();
                    }
                    break;
                }
                if len as usize > buf.len() {
                    out.clear();
                    break;
                }
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
                if i == 4095 {
                    out.clear();
                }
            }
            RegCloseKey(h);
        }
        out
    }

    /// Value names under a key (Run entries are values, not subkeys).
    pub fn reg_value_names(hive_name: &str, key: &str) -> Vec<String> {
        let mut out = Vec::new();
        if !reg_target_sane(key, None) {
            return out;
        }
        let Some((root, subkey)) = reg_root_key(hive_name, key) else {
            return out;
        };
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(root, wide(&subkey).as_ptr(), 0, KEY_READ, &mut h) != 0 {
                return out;
            }
            for i in 0..512u32 {
                let mut buf = vec![0u16; 16384];
                let mut len = buf.len() as u32;
                let rc = RegEnumValueW(
                    h,
                    i,
                    buf.as_mut_ptr(),
                    &mut len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if rc != 0 {
                    // Same rule as reg_subkeys: only the clean
                    // end proves the list complete.
                    if rc != 259 {
                        out.clear();
                    }
                    break;
                }
                if len as usize > buf.len() {
                    out.clear();
                    break;
                }
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
                if i == 511 {
                    out.clear();
                }
            }
            RegCloseKey(h);
        }
        out
    }

    // ---------- detection ----------
    pub fn is_elevated() -> bool {
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            );
            CloseHandle(token);
            ok != 0 && elevation.TokenIsElevated != 0
        }
    }

    /// Raw SMBIOS via GetSystemFirmwareTable('RSMB'): memory devices and
    /// chassis type. The provider signature is 'RSMB' as a big-endian DWORD
    /// (0x52534D42); reading it little-endian silently returned no table.
    fn smbios_info() -> SmbiosInfo {
        unsafe {
            let sig = u32::from_be_bytes(*b"RSMB");
            let empty = SmbiosInfo {
                ram_sticks: 0,
                ram_speed_mhz: 0,
                chassis: None,
                ram_type: String::new(),
                ram_channels: None,
            };
            // Retry the sizing dance: the table size can change
            // between calls, and a mismatch is not "no SMBIOS".
            for _ in 0..3 {
                let size = GetSystemFirmwareTable(sig, 0, std::ptr::null_mut(), 0);
                if size == 0 || size > 1_000_000 {
                    return empty;
                }
                let mut buf = vec![0u8; size as usize];
                let got = GetSystemFirmwareTable(sig, 0, buf.as_mut_ptr(), size);
                if got == 0 || got > size {
                    continue;
                }
                buf.truncate(got as usize);
                // RawSMBIOSData header: 8 bytes, then the table.
                let table = if buf.len() > 8 { &buf[8..] } else { &[][..] };
                return parse_smbios(table);
            }
            empty
        }
    }

    /// Primary (internal) panel facts: current rate, rates at the current
    /// resolution, resolution, and how many distinct modes enumerate.
    /// External monitors are not changed by this app and are not claimed.
    fn display_info() -> (u32, Vec<u32>, u32, u32, u32) {
        unsafe {
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            let mut current = 0;
            if EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm) != 0 {
                // 0/1 is the Windows default-rate sentinel, not 1 Hz.
                current = if dm.dmDisplayFrequency > 1 {
                    dm.dmDisplayFrequency
                } else {
                    0
                };
            }
            let (w, h, bpp, orient) = (
                dm.dmPelsWidth,
                dm.dmPelsHeight,
                dm.dmBitsPerPel,
                dm.Anonymous1.Anonymous2.dmDisplayOrientation,
            );
            let mut rates = Vec::new();
            let mut modes: Vec<(u32, u32, u32)> = Vec::new();
            for i in 0..8192u32 {
                let mut m: DEVMODEW = std::mem::zeroed();
                m.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                if EnumDisplaySettingsW(std::ptr::null(), i, &mut m) == 0 {
                    break;
                }
                if m.dmDisplayFrequency > 1 && m.dmPelsWidth > 0 && m.dmPelsHeight > 0 {
                    let mode = (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency);
                    if !modes.contains(&mode) {
                        modes.push(mode);
                    }
                }
                if m.dmPelsWidth == w
                    && m.dmPelsHeight == h
                    && m.dmBitsPerPel == bpp
                    && m.Anonymous1.Anonymous2.dmDisplayOrientation == orient
                    && m.dmDisplayFrequency > 1
                {
                    rates.push(m.dmDisplayFrequency);
                }
            }
            rates.sort_unstable();
            rates.dedup();
            (current, rates, w, h, modes.len() as u32)
        }
    }

    /// HDR / advanced-colour state from the graphics configuration registry,
    /// when a configuration entry reports it. None means not readable.
    fn display_hdr() -> Option<bool> {
        // Registry configurations can cover stale or other displays.
        // Only a unanimous answer is claimed; disagreement is unknown.
        let base = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers\Configuration";
        let mut answer: Option<bool> = None;
        for config in reg_subkeys("HKLM", base) {
            for sub in ["00", "01"] {
                let key = format!("{base}\\{config}\\{sub}\\00");
                if let Some(RegVal::Dword(v)) = reg_read("HKLM", &key, "AdvancedColorEnabled") {
                    match answer {
                        None => answer = Some(v != 0),
                        Some(prev) if prev != (v != 0) => return None,
                        _ => {}
                    }
                }
            }
        }
        answer
    }

    fn set_refresh(hz: u32) -> Result<(), String> {
        unsafe {
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm) == 0 {
                return Err("EnumDisplaySettings failed".into());
            }
            if dm.dmDisplayFrequency == hz {
                return Ok(());
            }
            // Only apply an enumerated mode matching resolution, color depth
            // and orientation, so the switch cannot change anything else.
            let (w, h, bpp, orient) = (
                dm.dmPelsWidth,
                dm.dmPelsHeight,
                dm.dmBitsPerPel,
                dm.Anonymous1.Anonymous2.dmDisplayOrientation,
            );
            let mut found = false;
            for i in 0..8192u32 {
                let mut m: DEVMODEW = std::mem::zeroed();
                m.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                if EnumDisplaySettingsW(std::ptr::null(), i, &mut m) == 0 {
                    break;
                }
                if m.dmPelsWidth == w
                    && m.dmPelsHeight == h
                    && m.dmBitsPerPel == bpp
                    && m.Anonymous1.Anonymous2.dmDisplayOrientation == orient
                    && m.dmDisplayFrequency == hz
                {
                    dm = m;
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(format!("{hz} Hz not enumerated at {w}x{h}"));
            }
            dm.dmFields = DM_DISPLAYFREQUENCY;
            let test = ChangeDisplaySettingsExW(
                std::ptr::null(),
                &dm,
                std::ptr::null_mut(),
                CDS_TEST,
                std::ptr::null(),
            );
            if test != DISP_CHANGE_SUCCESSFUL {
                return Err(format!("CDS_TEST rejected {hz} Hz (code {test})"));
            }
            let rc = ChangeDisplaySettingsExW(
                std::ptr::null(),
                &dm,
                std::ptr::null_mut(),
                CDS_UPDATEREGISTRY,
                std::ptr::null(),
            );
            if rc != DISP_CHANGE_SUCCESSFUL {
                return Err(format!("ChangeDisplaySettings {hz} Hz failed (code {rc})"));
            }
            Ok(())
        }
    }

    /// Set internal-panel brightness through the Windows display driver
    /// (IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS on \\.\LCD). Own OS API only:
    /// no external app, no WMI service, no EC writes. Returns Err with a
    /// plain reason when the panel/driver does not support it; the power
    /// plan brightness value still applies in that case.
    fn set_panel_brightness(ac_percent: u32, dc_percent: u32) -> Result<(), String> {
        use windows_sys::Win32::Storage::FileSystem::*;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        const IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS: u32 = 0x0023_04A8;
        // DISPLAY_BRIGHTNESS: policy byte (1 = AC, 2 = DC, 3 = both),
        // then AC and DC levels 0-100.
        let input: [u8; 3] = [3, ac_percent.min(100) as u8, dc_percent.min(100) as u8];
        unsafe {
            let path = wide(r"\\.\LCD");
            let handle = CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err("internal panel brightness device not available".into());
            }
            let mut returned: u32 = 0;
            let ok = DeviceIoControl(
                handle,
                IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
                input.as_ptr() as *const _,
                input.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            );
            let err = if ok == 0 {
                Some(windows_sys::Win32::Foundation::GetLastError())
            } else {
                None
            };
            windows_sys::Win32::Foundation::CloseHandle(handle);
            match err {
                None => Ok(()),
                Some(code) => Err(format!(
                    "panel driver rejected brightness set (error {code})"
                )),
            }
        }
    }

    fn vendor_software() -> Vec<String> {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
        let pf86 =
            std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
        let checks: &[(&str, &[&str])] = &[
            ("MSI Center", &["MSI\\MSI Center"]),
            ("Armoury Crate", &["ASUS\\Armoury Crate"]),
            (
                "Lenovo Vantage",
                &["Lenovo\\Lenovo Vantage", "Lenovo\\ImController"],
            ),
            ("OMEN Gaming Hub", &["HP\\OMEN Gaming Hub"]),
            (
                "Alienware Command Center",
                &[
                    "Alienware\\Alienware Command Center",
                    "Dell\\Alienware Command Center",
                ],
            ),
            ("PredatorSense", &["Acer\\PredatorSense"]),
            ("NitroSense", &["Acer\\NitroSense"]),
            (
                "Razer Synapse",
                &["Razer\\Synapse3", "Razer\\Razer Central"],
            ),
            ("Gigabyte Control Center", &["GIGABYTE\\Control Center"]),
            ("Samsung Settings", &["Samsung\\SamsungSettings"]),
            (
                "LG Control Center",
                &["LG Electronics\\LG Control Center", "LG\\LG Control Center"],
            ),
        ];
        // Only absolute roots: a relative env value would probe
        // the working directory and could claim vendor software
        // from a planted folder there.
        let roots: Vec<&String> = [&pf, &pf86]
            .into_iter()
            .filter(|root| Path::new(root).is_absolute())
            .collect();
        let mut found = Vec::new();
        for (name, rels) in checks {
            for rel in *rels {
                if roots.iter().any(|root| Path::new(root).join(rel).exists()) {
                    found.push(name.to_string());
                    break;
                }
            }
        }
        found
    }

    /// Microsoft Edge presence + major version, from the BLBeacon keys and
    /// the installed exe. Used to pick the right policy generation.
    /// Major version from a PE file's version resource, or None.
    /// Read-only, no process start, no network.
    fn file_major_version(path: &Path) -> Option<u32> {
        use windows_sys::Win32::Storage::FileSystem::*;
        unsafe {
            let w = wide(&path.display().to_string());
            let mut handle: u32 = 0;
            let size = GetFileVersionInfoSizeW(w.as_ptr(), &mut handle);
            if size == 0 || size > 4 * 1024 * 1024 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            if GetFileVersionInfoW(w.as_ptr(), 0, size, buf.as_mut_ptr() as *mut _) == 0 {
                return None;
            }
            let mut info: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut len: u32 = 0;
            let root = wide("\\");
            if VerQueryValueW(buf.as_ptr() as *const _, root.as_ptr(), &mut info, &mut len) == 0
                || info.is_null()
                || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
            {
                return None;
            }
            // info points inside a byte buffer: alignment is not
            // guaranteed, so fields are read unaligned, and only
            // after proving the block lies inside the buffer.
            let start = info as usize;
            let base = buf.as_ptr() as usize;
            if start < base || start + len as usize > base + buf.len() {
                return None;
            }
            let fixed = std::ptr::read_unaligned(info as *const VS_FIXEDFILEINFO);
            if fixed.dwSignature != VS_FFI_SIGNATURE as u32 {
                return None;
            }
            Some(fixed.dwFileVersionMS >> 16)
        }
    }

    fn edge_info() -> (Option<u32>, String) {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
        let pf86 =
            std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
        let local = std::env::var("LocalAppData").unwrap_or_default();
        // Only absolute roots: an empty/relative env value would
        // probe a path relative to the working directory and could
        // mistake a planted msedge.exe there for the real Edge.
        let exe = [&pf86, &pf, &local]
            .into_iter()
            .filter(|root| Path::new(root).is_absolute())
            .map(|root| Path::new(root).join(r"Microsoft\Edge\Application\msedge.exe"))
            .find(|p| p.is_file());
        // Version from the installed binary first (that is what runs), then
        // the BLBeacon registry value as a fallback.
        let version = exe
            .as_ref()
            .and_then(|p| file_major_version(p))
            .map(|m| m.to_string())
            .or_else(|| {
                reg_read_string("HKLM", r"Software\Microsoft\Edge\BLBeacon", "version").or_else(
                    || reg_read_string("HKCU", r"Software\Microsoft\Edge\BLBeacon", "version"),
                )
            });
        let major = version
            .as_deref()
            .and_then(|v| v.split('.').next())
            .and_then(|n| n.parse::<u32>().ok());
        // Presence requires the exe: a stale BLBeacon version after
        // uninstall must not write policies for an absent browser.
        // The beacon is only a version fallback when the exe exists.
        let detail = match (&version, exe.is_some()) {
            (Some(v), true) => format!("Microsoft Edge {v}"),
            (None, true) => "Microsoft Edge installed, version unreadable".into(),
            (_, false) => "Microsoft Edge not found; Edge policies skipped".into(),
        };
        (
            if exe.is_some() {
                major.or(Some(0))
            } else {
                None
            },
            detail,
        )
    }

    /// One discovery path for every app, versioned folders included.
    fn discover_all_apps() -> Vec<DiscoveredApp> {
        discover_apps_with_dirs(
            &|k| std::env::var(k).ok(),
            &|p| Path::new(p).is_file(),
            &|dir| {
                std::fs::read_dir(dir)
                    .map(|entries| {
                        entries
                            .flatten()
                            .filter_map(|e| e.file_name().into_string().ok())
                            .collect()
                    })
                    .unwrap_or_default()
            },
        )
    }

    /// Browser policy gate: a policy is written only for a browser whose
    /// executable discovery actually found.
    fn browser_presence(apps: &[DiscoveredApp]) -> BrowserPresence {
        BrowserPresence {
            chrome: apps.iter().any(|a| a.name == "Chrome"),
            brave: apps.iter().any(|a| a.name == "Brave"),
        }
    }

    /// Present display devices from SetupAPI (DIGCF_PRESENT), so stale
    /// registry class entries for removed adapters are not reported as
    /// installed GPUs. None when the query itself fails (the caller
    /// then falls back to the registry class list); Some(empty) is a
    /// real answer - no present device - and must not resurrect
    /// removed adapters from the registry.
    fn present_display_devices() -> Option<Vec<String>> {
        use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
        // GUID_DEVCLASS_DISPLAY
        let class_guid = windows_sys::core::GUID {
            data1: 0x4d36e968,
            data2: 0xe325,
            data3: 0x11ce,
            data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
        };
        let mut out: Vec<String> = Vec::new();
        unsafe {
            let devs = SetupDiGetClassDevsW(
                &class_guid,
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT,
            );
            if devs == 0 || devs == INVALID_HANDLE_VALUE as isize {
                return None;
            }
            let mut enumerated = 0u32;
            let mut complete = false;
            for index in 0..64u32 {
                let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
                if SetupDiEnumDeviceInfo(devs, index, &mut info) == 0 {
                    // ERROR_NO_MORE_ITEMS (259) is the clean end;
                    // anything else is a failed query, not an empty one.
                    if GetLastError() != 259 {
                        SetupDiDestroyDeviceInfoList(devs);
                        return None;
                    }
                    complete = true;
                    break;
                }
                enumerated += 1;
                let mut accepted = false;
                let mut virtual_only = false;
                for property in [SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME] {
                    let mut buf = [0u16; 256];
                    let mut needed: u32 = 0;
                    let mut ty: u32 = 0;
                    if SetupDiGetDeviceRegistryPropertyW(
                        devs,
                        &info,
                        property,
                        &mut ty,
                        buf.as_mut_ptr() as *mut u8,
                        (buf.len() * 2) as u32,
                        &mut needed,
                    ) != 0
                    {
                        // A name that does not fit, or has no
                        // terminator in the buffer, is truncated
                        // data, not an adapter name.
                        if needed as usize > buf.len() * 2 {
                            continue;
                        }
                        let Some(len) = buf.iter().position(|c| *c == 0) else {
                            continue;
                        };
                        let name = String::from_utf16_lossy(&buf[..len]).trim().to_string();
                        if name.is_empty() {
                            continue;
                        }
                        if is_virtual_gpu(&name) {
                            virtual_only = true;
                            continue;
                        }
                        // One entry per device instance: two
                        // identical cards are two adapters.
                        out.push(name);
                        accepted = true;
                        break;
                    }
                }
                if !accepted && !virtual_only {
                    // A present adapter this query cannot name:
                    // skipping it would misreport the GPU set
                    // (hybrid read as single-GPU), so the whole
                    // query answers unknown and the registry
                    // fallback may speak.
                    SetupDiDestroyDeviceInfoList(devs);
                    return None;
                }
            }
            SetupDiDestroyDeviceInfoList(devs);
            if !complete {
                return None;
            }
            // Devices present but none nameable: the query did not
            // really answer, so the registry fallback may speak.
            if enumerated > 0 && out.is_empty() {
                return None;
            }
        }
        Some(out)
    }

    /// Physical cores and hybrid split from the processor topology query.
    /// Efficiency class: a higher class is the more performant core type.
    fn cpu_topology() -> (Option<u32>, Option<u32>, Option<u32>) {
        use windows_sys::Win32::System::SystemInformation::{
            GetLogicalProcessorInformationEx, RelationProcessorCore,
        };
        unsafe {
            let mut len: u32 = 0;
            GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len);
            if len == 0 || len > 1024 * 1024 {
                return (None, None, None);
            }
            let mut buf = vec![0u8; len as usize];
            if GetLogicalProcessorInformationEx(
                RelationProcessorCore,
                buf.as_mut_ptr() as *mut _,
                &mut len,
            ) == 0
            {
                return (None, None, None);
            }
            // Parse only the bytes the OS says it filled, and
            // only a record walk that ends exactly there: a
            // truncated walk is unknown, not a smaller CPU.
            let filled = (len as usize).min(buf.len());
            let mut cores = 0u32;
            let mut classes: Vec<u8> = Vec::new();
            let mut offset = 0usize;
            while offset + 8 <= filled {
                let size = u32::from_le_bytes([
                    buf[offset + 4],
                    buf[offset + 5],
                    buf[offset + 6],
                    buf[offset + 7],
                ]) as usize;
                if size < 8 || offset + size > filled {
                    return (None, None, None);
                }
                // PROCESSOR_RELATIONSHIP follows the 8-byte header; its
                // EfficiencyClass byte is at offset 1 of that structure.
                if size > 9 {
                    classes.push(buf[offset + 9]);
                }
                cores += 1;
                offset += size;
            }
            if cores == 0 || offset != filled {
                return (None, None, None);
            }
            let distinct: Vec<u8> = {
                let mut v = classes.clone();
                v.sort_unstable();
                v.dedup();
                v
            };
            if distinct.len() > 1 && classes.len() as u32 == cores {
                let top = *distinct.iter().max().unwrap();
                let perf = classes.iter().filter(|c| **c == top).count() as u32;
                (Some(cores), Some(perf), Some(cores - perf))
            } else {
                (Some(cores), None, None)
            }
        }
    }

    pub fn detect_with_config(cfg: &Config) -> Hardware {
        let bios = "HARDWARE\\DESCRIPTION\\System\\BIOS";
        let manufacturer = reg_read_string("HKLM", bios, "SystemManufacturer")
            .or_else(|| reg_read_string("HKLM", bios, "BaseBoardManufacturer"))
            .unwrap_or_else(|| "Unknown".into());
        let model = reg_read_string("HKLM", bios, "SystemProductName")
            .or_else(|| reg_read_string("HKLM", bios, "BaseBoardProduct"))
            .unwrap_or_else(|| "Unknown model".into());
        let cpu = reg_read_string(
            "HKLM",
            "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
            "ProcessorNameString",
        )
        .unwrap_or_else(|| "Unknown CPU".into());
        let logical =
            reg_subkeys("HKLM", "HARDWARE\\DESCRIPTION\\System\\CentralProcessor").len() as u32;
        let hybrid = hybrid_cpu_hint(&cpu);
        // GPUs from display class registry (no driver query, never wakes dGPU).
        let class =
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let mut registry_gpus: Vec<(String, Option<u64>)> = Vec::new();
        for sub in reg_subkeys("HKLM", class) {
            if sub.chars().all(|c| c.is_ascii_digit()) {
                let key = format!("{class}\\{sub}");
                if let Some(desc) = reg_read_string("HKLM", &key, "DriverDesc") {
                    if is_virtual_gpu(&desc) {
                        continue;
                    }
                    // Dedicated memory from the registry only: reading it
                    // never wakes a sleeping discrete GPU.
                    let vram_mb = match reg_read("HKLM", &key, "HardwareInformation.qwMemorySize") {
                        Some(RegVal::Qword(bytes)) if bytes > 0 => Some(bytes / (1024 * 1024)),
                        _ => match reg_read("HKLM", &key, "HardwareInformation.MemorySize") {
                            Some(RegVal::Dword(bytes)) if bytes > 0 => {
                                Some(bytes as u64 / (1024 * 1024))
                            }
                            _ => None,
                        },
                    };
                    registry_gpus.push((desc, vram_mb));
                }
            }
        }
        // Present devices win over stale registry entries. When SetupAPI
        // does not answer, the placeholder-filtered registry list is used.
        let gpus: Vec<String> = match present_display_devices() {
            Some(present) => present,
            None => registry_gpus.iter().map(|(g, _)| g.clone()).collect(),
        };
        let display_gpus_now = display_adapters();
        let featured_now = featured_gpu_with_display(&gpus, &display_gpus_now);
        let gpu_vram_mb = featured_now.as_ref().and_then(|featured| {
            registry_gpus
                .iter()
                .find(|(g, _)| gpu_name_matches(g, featured))
                .and_then(|(_, vram)| *vram)
        });
        let smbios = smbios_info();
        let (sticks, speed) = (smbios.ram_sticks, smbios.ram_speed_mhz);
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        let ram_gb = unsafe {
            if GlobalMemoryStatusEx(&mut mem) != 0 {
                // Round to nearest GB: usable RAM is always a little under
                // the installed size, truncation would report 15 for 16.
                ((mem.ullTotalPhys + 512 * 1024 * 1024) / (1024 * 1024 * 1024)) as u32
            } else {
                0
            }
        };
        let (hz, rates, display_width, display_height, display_mode_count) = display_info();
        let mut sps: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        let (battery, ac, energy_saver_on) = unsafe {
            if GetSystemPowerStatus(&mut sps) != 0 {
                let b = battery_percent_from_raw(sps.BatteryLifePercent);
                let a = match sps.ACLineStatus {
                    1 => Some(true),
                    0 => Some(false),
                    _ => None,
                };
                // SystemStatusFlag: 1 = battery saver on, 0 = off.
                // Any other value stays unknown, never guessed.
                let saver = match sps.SystemStatusFlag {
                    1 => Some(true),
                    0 => Some(false),
                    _ => None,
                };
                (b, a, saver)
            } else {
                (None, None, None)
            }
        };
        let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let os_build = {
            let build = reg_read_string("HKLM", nt, "CurrentBuild");
            let ubr = match reg_read("HKLM", nt, "UBR") {
                Some(RegVal::Dword(d)) => Some(d),
                _ => None,
            };
            let display = reg_read_string("HKLM", nt, "DisplayVersion");
            match (display, build, ubr) {
                (Some(d), Some(b), Some(u)) => format!("Windows {d} (build {b}.{u})"),
                (Some(d), Some(b), None) => format!("Windows {d} (build {b})"),
                (None, Some(b), Some(u)) => format!("Windows build {b}.{u}"),
                (None, Some(b), None) => format!("Windows build {b}"),
                _ => "Windows (version unknown)".into(),
            }
        };
        let os_edition = reg_read_string("HKLM", nt, "ProductName")
            .or_else(|| reg_read_string("HKLM", nt, "EditionID"))
            .unwrap_or_default();
        let bios_version = reg_read_string("HKLM", bios, "BIOSVersion")
            .or_else(|| reg_read_string("HKLM", bios, "SystemBiosVersion"))
            .unwrap_or_default();
        let bios_date = reg_read_string("HKLM", bios, "BIOSReleaseDate").unwrap_or_default();
        // Explicit HibernateEnabled only: 0 disables hibernate outright
        // (hybrid sleep, hibernate timer and critical-battery hibernate
        // then cannot work); absent or unreadable stays unknown.
        let hibernate_enabled = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Control\Power",
            "HibernateEnabled",
        ) {
            Some(RegVal::Dword(d)) => Some(d != 0),
            Some(RegVal::Qword(q)) => Some(q != 0),
            _ => None,
        };
        // Explicit HiberFileType only: 1 is the reduced file, which
        // supports Fast Startup only, never hibernate or hybrid sleep;
        // 2 is the full file. A custom HiberFileSizePercent of 40 or
        // more counts as a full file even when the type says reduced.
        // Anything else stays unknown.
        let hiberfile_reduced = {
            let size_percent = match reg_read(
                "HKLM",
                r"SYSTEM\CurrentControlSet\Control\Power",
                "HiberFileSizePercent",
            ) {
                Some(RegVal::Dword(d)) => Some(u64::from(d)),
                Some(RegVal::Qword(q)) => Some(q),
                _ => None,
            };
            if size_percent.is_some_and(|p| p >= 40) {
                Some(false)
            } else {
                match reg_read(
                    "HKLM",
                    r"SYSTEM\CurrentControlSet\Control\Power",
                    "HiberFileType",
                ) {
                    Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
                    Some(RegVal::Dword(2)) | Some(RegVal::Qword(2)) => Some(false),
                    _ => None,
                }
            }
        };
        // Explicit HiberbootEnabled only: 1 means Shut Down hibernates
        // the kernel session (Fast Startup), 0 a full power-off;
        // absent or unreadable stays unknown. Read-only: neither
        // state is a problem and the app never changes it.
        let fast_startup_enabled = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Power",
            "HiberbootEnabled",
        ) {
            Some(RegVal::Dword(d)) => Some(d != 0),
            Some(RegVal::Qword(q)) => Some(q != 0),
            _ => None,
        };
        // Sleep model from GetPwrCapabilities: AoAc means the S0 low
        // power idle model (Modern Standby), SystemS3 means the OS
        // supports traditional S3 sleep. A failed query stays unknown.
        // Read-only: neither model is a problem and the app never
        // changes it or suggests a registry override.
        let (modern_standby, s3_sleep) = {
            let mut caps: SYSTEM_POWER_CAPABILITIES = unsafe { std::mem::zeroed() };
            if unsafe { GetPwrCapabilities(&mut caps) } {
                (Some(caps.AoAc), Some(caps.SystemS3))
            } else {
                (None, None)
            }
        };
        // Explicit PowerThrottlingOff only: 1 turns Windows Power
        // Throttling off system-wide (background work no longer held
        // to the most energy-efficient modes), 0 is an explicit not
        // forced off; absent, unreadable or another value stays
        // unknown. Read-only: the app never writes this value.
        let power_throttling_off = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling",
            "PowerThrottlingOff",
        ) {
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(false),
            _ => None,
        };
        // Explicit HwSchMode only: 2 turns hardware-accelerated GPU
        // scheduling on (supported GPU schedules its own work), 1
        // turns it off; absent, unreadable or another value stays
        // unknown, where Windows and the driver use their default.
        // Read-only: results vary by GPU and driver and a change
        // needs a restart, so the app never writes this value.
        let gpu_scheduling = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
            "HwSchMode",
        ) {
            Some(RegVal::Dword(2)) | Some(RegVal::Qword(2)) => Some(true),
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(false),
            _ => None,
        };
        // Explicit memory integrity Enabled only: 1 configures
        // kernel mode code integrity in the hypervisor-protected
        // environment, 0 configures it off; absent, unreadable or
        // another value stays unknown, where Windows may still
        // enable it by default on eligible machines. Read-only:
        // neither state is a problem, turning it off is never
        // suggested, and the app never writes this value.
        let memory_integrity = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity",
            "Enabled",
        ) {
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(false),
            _ => None,
        };
        // Explicit UEFISecureBootEnabled only: 1 means Windows
        // reports Secure Boot enabled, 0 means it reports it off;
        // absent, unreadable or another value stays unknown
        // (legacy boot or unsupported firmware is not proof of
        // off). Read-only: the value reports firmware state and
        // editing it enables nothing, so the app never writes it.
        let secure_boot = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Control\SecureBoot\State",
            "UEFISecureBootEnabled",
        ) {
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(false),
            _ => None,
        };
        // Explicit User Account Control values only, from the
        // Policies\System key: EnableLUA 1 is Admin Approval
        // Mode on (the default), 0 is UAC off entirely;
        // ConsentPromptBehaviorAdmin 0 is "elevate without
        // prompting" (Never notify), 1-5 are the prompting
        // behaviours. Absent, unreadable or another value stays
        // unknown. Read-only: UAC is a security choice and
        // changing EnableLUA needs a restart, so neither value
        // is ever written.
        let uac_enabled = match reg_read(
            "HKLM",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
            "EnableLUA",
        ) {
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(false),
            _ => None,
        };
        let uac_never_notify = match reg_read(
            "HKLM",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
            "ConsentPromptBehaviorAdmin",
        ) {
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(true),
            Some(RegVal::Dword(1..=5)) | Some(RegVal::Qword(1..=5)) => Some(false),
            _ => None,
        };
        // Explicit delete-notification switches only: the
        // all-volumes policy value (1 disables for all volumes,
        // 0 is the documented enabling default) and the NTFS
        // value behind fsutil behavior DisableDeleteNotify
        // (1 off, 0 on). Absent, unreadable or another value
        // stays unknown. Read-only: neither value is ever
        // written and fsutil is never run.
        let delete_notify_policy_disabled = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Policies",
            "DisableDeleteNotification",
        ) {
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(false),
            _ => None,
        };
        let ntfs_delete_notify_disabled = match reg_read(
            "HKLM",
            r"SYSTEM\CurrentControlSet\Control\FileSystem",
            "NtfsDisableDeleteNotify",
        ) {
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(false),
            _ => None,
        };
        // Explicit Windows firewall profile states only:
        // EnableFirewall 0 is off and 1 is on under each profile
        // node of SharedAccess FirewallPolicy (StandardProfile is
        // the private profile). A profile found off is named even
        // if another could not be read; no off profile plus an
        // unread one stays unknown instead of claiming all on.
        // Read-only: no firewall value is ever written.
        let firewall_off_profiles = {
            let mut off: Vec<String> = Vec::new();
            let mut all_read = true;
            for (code, node) in [
                ("domain", "DomainProfile"),
                ("private", "StandardProfile"),
                ("public", "PublicProfile"),
            ] {
                match reg_read(
                    "HKLM",
                    &format!(
                        r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\{node}"
                    ),
                    "EnableFirewall",
                ) {
                    Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => off.push(code.to_string()),
                    Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => {}
                    _ => all_read = false,
                }
            }
            if off.is_empty() && !all_read {
                None
            } else {
                Some(off)
            }
        };
        // Explicit automatic-update policy only: NoAutoUpdate 1
        // disables Automatic Updates so available updates must
        // be downloaded and installed manually, 0 enables them.
        // Absent, unreadable or another value stays unknown,
        // because no policy value does not prove the Settings
        // pause state or another servicing route. Read-only:
        // the value is never written.
        let automatic_updates_disabled = match reg_read(
            "HKLM",
            r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
            "NoAutoUpdate",
        ) {
            Some(RegVal::Dword(1)) | Some(RegVal::Qword(1)) => Some(true),
            Some(RegVal::Dword(0)) | Some(RegVal::Qword(0)) => Some(false),
            _ => None,
        };
        // Incoming Remote Desktop, resolved from the explicit
        // fDenyTSConnections values: local switch 0 allows and
        // 1 denies, a policy 1 blocks whatever the local switch
        // says. reg_read_ex tells an absent policy (readable,
        // not blocking) from an unreadable one (unknown beside
        // a local allow). Read-only: neither value is written.
        let remote_desktop_allowed = {
            let read_deny = |key: &str| match reg_read_ex("HKLM", key, "fDenyTSConnections") {
                Ok(Some(RegVal::Dword(v @ 0..=1))) => (Some(v), true),
                Ok(Some(RegVal::Qword(v @ 0..=1))) => (Some(v as u32), true),
                Ok(None) => (None, true),
                _ => (None, false),
            };
            let (local, _) = read_deny(r"SYSTEM\CurrentControlSet\Control\Terminal Server");
            let (policy, policy_readable) =
                read_deny(r"SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services");
            resolve_remote_desktop(local, policy, policy_readable)
        };
        // Pending-restart markers only: read, never cleared, and
        // Windows is never restarted by this app.
        let restart_pending_reasons = restart_pending_reasons();
        // Milliseconds since Windows started. Includes sleep and
        // hibernation; labelled as such wherever it is shown.
        let uptime_seconds = Some(unsafe { GetTickCount64() } / 1000);
        // Visible display monitors only (SM_CMONITORS); zero or
        // less is not a real desktop, so it stays unknown.
        let display_count = match unsafe { GetSystemMetrics(SM_CMONITORS) } {
            n if n > 0 => Some(n as u32),
            _ => None,
        };
        // Memory commit from GetPerformanceInfo: CommitTotal,
        // CommitLimit and CommitPeak are page counts, so each
        // is scaled by PageSize with checked arithmetic; any
        // failure leaves that value unknown. Read-only: the
        // paging file itself is never touched.
        let (commit_used_bytes, commit_limit_bytes, commit_peak_bytes) = {
            let mut info: PERFORMANCE_INFORMATION = unsafe { std::mem::zeroed() };
            info.cb = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
            if unsafe { GetPerformanceInfo(&mut info, info.cb) } != 0 && info.PageSize > 0 {
                let bytes = |pages: usize| (pages as u64).checked_mul(info.PageSize as u64);
                (
                    bytes(info.CommitTotal),
                    bytes(info.CommitLimit),
                    bytes(info.CommitPeak),
                )
            } else {
                (None, None, None)
            }
        };
        let _ = cfg;
        let mut notes = Vec::new();
        // Battery presence: a reported percentage or a battery device both
        // count. A desktop reports neither.
        let has_battery = battery.is_some() || battery_device_present();
        let kind = resolve_chassis(smbios.chassis, has_battery);
        let battery_detail = if has_battery {
            battery_detail()
        } else {
            BatteryDetail::default()
        };
        let battery_health = battery_detail.health_percent;
        let (storage, storage_model, storage_capacity_gb, storage_bus, storage_free_bytes) =
            system_drive_storage();
        let schemes = list_schemes();
        let power_plans: Vec<String> = schemes.iter().map(|(_, n)| n.clone()).collect();
        let active_plan = active_scheme()
            .and_then(|g| {
                schemes
                    .iter()
                    .find(|(sg, _)| *sg == g)
                    .map(|(_, n)| n.clone())
            })
            .unwrap_or_default();
        let discovered_apps = discover_all_apps();
        // Battery rate from the battery driver (IOCTL_BATTERY), which
        // never touches the discrete GPU: discharge watts on battery,
        // charge watts plugged in, never both.
        let (discharge_watts, charge_watts) = match ac {
            Some(false) => (battery_rate_watts().0, None),
            Some(true) => (None, battery_rate_watts().1),
            None => (None, None),
        };
        match kind {
            ChassisKind::Desktop => notes.push(
                "Desktop detected: no battery or lid. Battery, lid, brightness and Energy Saver settings are skipped with a reason.".into(),
            ),
            ChassisKind::Handheld => notes.push(
                "Handheld detected: the full table is kept and the class is labelled.".into(),
            ),
            ChassisKind::Unknown => notes.push(
                "Machine class could not be determined: safe fallback in use, labelled as unknown.".into(),
            ),
            ChassisKind::Laptop => {}
        }
        let (cpu_cores, cpu_perf_cores, cpu_eff_cores) = cpu_topology();
        Hardware {
            manufacturer,
            model,
            cpu: cpu.clone(),
            logical_processors: logical,
            hybrid_cpu_hint: hybrid,
            gpus,
            ram_total_gb: ram_gb,
            ram_sticks: sticks,
            ram_speed_mhz: speed,
            display_gpus: display_gpus_now,
            display_current_hz: hz,
            display_rates_hz: rates,
            cpu_cores,
            cpu_perf_cores,
            cpu_eff_cores,
            gpu_vram_mb,
            display_width,
            display_height,
            display_mode_count,
            display_hdr: display_hdr(),
            ram_type: smbios.ram_type.clone(),
            ram_channels: smbios.ram_channels,
            storage_model,
            storage_capacity_gb,
            storage_bus,
            storage_free_bytes,
            battery_design_mwh: battery_detail.design_mwh,
            battery_full_mwh: battery_detail.full_mwh,
            battery_cycles: battery_detail.cycles,
            battery_temperature_tenths_c: battery_detail.temperature_tenths_c,
            os_edition,
            bios_version,
            bios_date,
            active_plan,
            hibernate_enabled,
            hiberfile_reduced,
            fast_startup_enabled,
            modern_standby,
            s3_sleep,
            power_throttling_off,
            gpu_scheduling,
            memory_integrity,
            secure_boot,
            uac_enabled,
            uac_never_notify,
            delete_notify_policy_disabled,
            ntfs_delete_notify_disabled,
            firewall_off_profiles,
            automatic_updates_disabled,
            restart_pending_reasons,
            uptime_seconds,
            energy_saver_on,
            display_count,
            remote_desktop_allowed,
            commit_used_bytes,
            commit_limit_bytes,
            commit_peak_bytes,
            battery_percent: battery,
            on_ac: ac,
            os_build,
            vendor_software: vendor_software(),
            elevated: is_elevated(),
            chassis: smbios.chassis,
            chassis_kind: kind,
            cpu_vendor: cpu_vendor(&cpu),
            has_battery,
            battery_health,
            storage,
            power_plans,
            discovered_apps,
            discharge_watts,
            charge_watts,
            // Not detected yet: the UI sets this from the detection
            // result when it lands; Unknown until then.
            current_mode: CurrentMode::Unknown,
            notes,
        }
    }

    /// True when Windows reports a battery device at all. Uses the same
    /// battery interface enumeration as the discharge read; never touches
    /// the discrete GPU.
    fn battery_device_present() -> bool {
        use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
        unsafe {
            let devs = SetupDiGetClassDevsW(
                &GUID_DEVICE_BATTERY,
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if devs == 0 || devs == INVALID_HANDLE_VALUE as isize {
                return false;
            }
            let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            let found = SetupDiEnumDeviceInterfaces(
                devs,
                std::ptr::null(),
                &GUID_DEVICE_BATTERY,
                0,
                &mut iface,
            ) != 0;
            SetupDiDestroyDeviceInfoList(devs);
            found
        }
    }

    #[derive(Default)]
    struct BatteryDetail {
        health_percent: Option<u32>,
        design_mwh: Option<u32>,
        full_mwh: Option<u32>,
        cycles: Option<u32>,
        temperature_tenths_c: Option<i32>,
    }

    /// Battery health, design/full capacity, cycle count and pack
    /// temperature from the battery
    /// driver. Relative-capacity batteries report none of these honestly.
    fn battery_detail() -> BatteryDetail {
        use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
        use windows_sys::Win32::Storage::FileSystem::*;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        unsafe {
            let devs = SetupDiGetClassDevsW(
                &GUID_DEVICE_BATTERY,
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if devs == 0 || devs == INVALID_HANDLE_VALUE as isize {
                return BatteryDetail::default();
            }
            // Every pack is read and aggregated: stopping at the
            // first pack mixed one pack's capacity with the
            // all-packs percent on dual-battery machines.
            let mut packs: Vec<BatteryPack> = Vec::new();
            let mut enumerated = 0usize;
            let mut complete = false;
            for index in 0..16u32 {
                let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(
                    devs,
                    std::ptr::null(),
                    &GUID_DEVICE_BATTERY,
                    index,
                    &mut iface,
                ) == 0
                {
                    // Only the clean end proves completeness;
                    // a failed enumeration (or the cap) counts
                    // as an unreadable pack below, so totals
                    // over the readable subset stay partial.
                    if GetLastError() == 259 {
                        complete = true;
                    }
                    break;
                }
                enumerated += 1;
                let mut needed: u32 = 0;
                SetupDiGetDeviceInterfaceDetailW(
                    devs,
                    &iface,
                    std::ptr::null_mut(),
                    0,
                    &mut needed,
                    std::ptr::null_mut(),
                );
                if needed == 0 || needed > 4096 {
                    continue;
                }
                let mut raw = vec![0u32; (needed as usize).div_ceil(4)];
                let detail = raw.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(
                    devs,
                    &iface,
                    detail,
                    needed,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) == 0
                {
                    continue;
                }
                let h = CreateFileW(
                    (*detail).DevicePath.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    std::ptr::null_mut(),
                );
                if h.is_null() || h == INVALID_HANDLE_VALUE {
                    continue;
                }
                let mut tag: u32 = 0;
                let mut got: u32 = 0;
                let ok = DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_TAG,
                    std::ptr::null(),
                    0,
                    &mut tag as *mut u32 as *mut _,
                    std::mem::size_of::<u32>() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                );
                if ok == 0 || tag == 0 || got < std::mem::size_of::<u32>() as u32 {
                    CloseHandle(h);
                    continue;
                }
                let mut info: BATTERY_INFORMATION = std::mem::zeroed();
                let mut q = BATTERY_QUERY_INFORMATION {
                    BatteryTag: tag,
                    InformationLevel: BatteryInformation,
                    AtRate: 0,
                };
                let ok = DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_INFORMATION,
                    &mut q as *mut _ as *const _,
                    std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                    &mut info as *mut _ as *mut _,
                    std::mem::size_of::<BATTERY_INFORMATION>() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                );
                let info_got = got;
                // Pack temperature is optional in the battery API:
                // many drivers answer ERROR_INVALID_FUNCTION, then it
                // stays unknown instead of borrowing another sensor.
                let mut temperature: u32 = 0;
                let mut tq = BATTERY_QUERY_INFORMATION {
                    BatteryTag: tag,
                    InformationLevel: BatteryTemperature,
                    AtRate: 0,
                };
                let tok = DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_INFORMATION,
                    &mut tq as *mut _ as *const _,
                    std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                    &mut temperature as *mut u32 as *mut _,
                    std::mem::size_of::<u32>() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                );
                let temperature_tenths_c = if tok != 0 && got >= std::mem::size_of::<u32>() as u32 {
                    battery_temperature_tenths_c(temperature)
                } else {
                    None
                };
                CloseHandle(h);
                // A short answer leaves zeroed fields that must
                // not read as real capacities.
                let readable = ok != 0
                    && info_got >= std::mem::size_of::<BATTERY_INFORMATION>() as u32
                    && (info.Capabilities & BATTERY_CAPACITY_RELATIVE) == 0;
                packs.push(BatteryPack {
                    design_mwh: (readable && info.DesignedCapacity > 0)
                        .then_some(info.DesignedCapacity),
                    full_mwh: (readable && info.FullChargedCapacity > 0)
                        .then_some(info.FullChargedCapacity),
                    cycles: (readable && info.CycleCount > 0).then_some(info.CycleCount),
                    temperature_tenths_c,
                });
            }
            SetupDiDestroyDeviceInfoList(devs);
            if !complete {
                enumerated += 1;
            }
            // A pack that could not be opened at all still counts:
            // totals over the readable subset would be partial.
            while packs.len() < enumerated {
                packs.push(BatteryPack::default());
            }
            let agg = aggregate_battery_packs(&packs);
            BatteryDetail {
                health_percent: battery_health_percent(&agg),
                design_mwh: agg.design_mwh,
                full_mwh: agg.full_mwh,
                cycles: agg.cycles,
                temperature_tenths_c: agg.temperature_tenths_c,
            }
        }
    }

    /// System-drive storage facts from a storage query on the system
    /// volume only: model, bus and capacity. The registry driver-service
    /// check is only a fallback for the bus class. Unknown stays unknown;
    /// a model name is never used to guess a bus.
    fn system_drive_storage() -> (StorageKind, String, Option<u64>, String, Option<u64>) {
        use windows_sys::Win32::Storage::FileSystem::*;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
        const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x0007_405C;
        // Only a plain drive letter is trusted from the
        // environment: anything else could point the volume
        // query at a different device than the system drive.
        let system_drive = std::env::var("SystemDrive")
            .ok()
            .filter(|drive| {
                let bytes = drive.as_bytes();
                bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
            })
            .unwrap_or_else(|| "C:".into());
        let volume = format!(r"\\.\{system_drive}");
        let mut model = String::new();
        let mut bus = String::new();
        let mut kind = StorageKind::Unknown;
        let mut capacity_gb: Option<u64> = None;
        // Free space available to the caller on the system volume
        // (quota-aware), read-only. Implausible answers (no total, or
        // more free than total) stay unknown instead of diagnosed.
        let root = if system_drive.ends_with('\\') {
            system_drive.clone()
        } else {
            format!(r"{system_drive}\")
        };
        let mut free_bytes: Option<u64> = None;
        unsafe {
            let mut free_caller: u64 = 0;
            let mut total_bytes: u64 = 0;
            let mut total_free: u64 = 0;
            let ok = GetDiskFreeSpaceExW(
                wide(&root).as_ptr(),
                &mut free_caller,
                &mut total_bytes,
                &mut total_free,
            );
            if ok != 0 && total_bytes > 0 && free_caller <= total_bytes {
                free_bytes = Some(free_caller);
            }
        }
        unsafe {
            let h = CreateFileW(
                wide(&volume).as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                // STORAGE_PROPERTY_QUERY { PropertyId=0 (device), QueryType=0 }
                let query: [u32; 3] = [0, 0, 0];
                let mut descriptor = vec![0u8; 1024];
                let mut got: u32 = 0;
                let ok = DeviceIoControl(
                    h,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    query.as_ptr() as *const _,
                    (query.len() * 4) as u32,
                    descriptor.as_mut_ptr() as *mut _,
                    descriptor.len() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                );
                // Never trust a byte count past the allocation.
                let got = got.min(descriptor.len() as u32);
                if ok != 0 && got >= 36 {
                    let offset = |at: usize| -> usize {
                        u32::from_le_bytes([
                            descriptor[at],
                            descriptor[at + 1],
                            descriptor[at + 2],
                            descriptor[at + 3],
                        ]) as usize
                    };
                    let text_at = |at: usize| -> String {
                        if at == 0 || at >= got as usize {
                            return String::new();
                        }
                        let end = descriptor[at..got as usize]
                            .iter()
                            .position(|b| *b == 0)
                            .map(|n| at + n)
                            .unwrap_or(got as usize);
                        String::from_utf8_lossy(&descriptor[at..end])
                            .trim()
                            .to_string()
                    };
                    let vendor = text_at(offset(12));
                    let product = text_at(offset(16));
                    model = [vendor, product]
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    // STORAGE_BUS_TYPE at descriptor offset 28.
                    let bus_type = offset(28);
                    // Seek-penalty query (PropertyId 7) separates a spinning
                    // SATA disk from an SSD. Without an answer the SATA kind
                    // stays unknown rather than guessed.
                    let seek_query: [u32; 3] = [7, 0, 0];
                    let mut seek = [0u8; 12];
                    let mut seek_got: u32 = 0;
                    let seek_ok = DeviceIoControl(
                        h,
                        IOCTL_STORAGE_QUERY_PROPERTY,
                        seek_query.as_ptr() as *const _,
                        (seek_query.len() * 4) as u32,
                        seek.as_mut_ptr() as *mut _,
                        seek.len() as u32,
                        &mut seek_got,
                        std::ptr::null_mut(),
                    );
                    let incurs_seek = if seek_ok != 0 && seek_got >= 9 {
                        Some(seek[8] != 0)
                    } else {
                        None
                    };
                    (kind, bus) =
                        storage_bus_label(u32::try_from(bus_type).unwrap_or(u32::MAX), incurs_seek);
                }
                let mut length: i64 = 0;
                let mut got2: u32 = 0;
                let ok = DeviceIoControl(
                    h,
                    IOCTL_DISK_GET_LENGTH_INFO,
                    std::ptr::null(),
                    0,
                    &mut length as *mut i64 as *mut _,
                    8,
                    &mut got2,
                    std::ptr::null_mut(),
                );
                if ok != 0 && got2 >= 8 && length > 0 {
                    capacity_gb = Some((length as u64) / 1_000_000_000);
                }
                CloseHandle(h);
            }
        }
        if kind == StorageKind::Unknown && bus.is_empty() {
            // Fallback: driver service of disk class entries. This can name
            // a bus class, never a model or a capacity.
            let class =
                r"SYSTEM\CurrentControlSet\Control\Class\{4d36e967-e325-11ce-bfc1-08002be10318}";
            let entries: Vec<String> = reg_subkeys("HKLM", class)
                .into_iter()
                .filter(|sub| sub.chars().all(|c| c.is_ascii_digit()))
                .collect();
            // With several disks, another drive's service must never
            // label the system drive. One entry only, or unknown.
            if entries.len() != 1 {
                return (kind, model, capacity_gb, bus, free_bytes);
            }
            let mut saw_sata = false;
            let mut saw_hdd = false;
            for sub in entries {
                if !sub.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                let key = format!("{class}\\{sub}");
                let svc = reg_read_string("HKLM", &key, "Service")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if svc.contains("stornvme") {
                    kind = StorageKind::Nvme;
                    bus = "NVMe (driver service)".into();
                    break;
                }
                if svc.contains("storahci") {
                    saw_sata = true;
                }
                if let Some(RegVal::Dword(1)) = reg_read("HKLM", &key, "Rotational") {
                    saw_hdd = true;
                }
            }
            if kind == StorageKind::Unknown {
                if saw_hdd {
                    kind = StorageKind::Hdd;
                } else if saw_sata {
                    kind = StorageKind::Sata;
                    bus = "SATA (driver service)".into();
                }
            }
        }
        (kind, model, capacity_gb, bus, free_bytes)
    }

    /// Battery rate in watts as (discharge, charge), from
    /// IOCTL_BATTERY_QUERY_STATUS: Rate is mW, negative while
    /// discharging, positive while charging, with the matching
    /// BATTERY_DISCHARGING / BATTERY_CHARGING power-state flag.
    /// Talks to the battery driver only: no GPU contact, no NVML, no
    /// nvidia-smi. Each side stays None when the battery does not
    /// report that rate (some report only discharging rates) or uses
    /// relative-capacity units (where the rate is not mW).
    fn battery_rate_watts() -> (Option<f32>, Option<f32>) {
        use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
        use windows_sys::Win32::Storage::FileSystem::*;
        use windows_sys::Win32::System::IO::DeviceIoControl;
        unsafe {
            let devs = SetupDiGetClassDevsW(
                &GUID_DEVICE_BATTERY,
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if devs == 0 || devs == INVALID_HANDLE_VALUE as isize {
                return (None, None);
            }
            // Rates sum across packs; one unreadable pack makes the
            // total unknown instead of silently partial.
            let mut packs: Vec<(Option<f32>, Option<f32>, bool)> = Vec::new();
            let mut enumerated = 0usize;
            let mut complete = false;
            for index in 0..16u32 {
                let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                iface.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(
                    devs,
                    std::ptr::null(),
                    &GUID_DEVICE_BATTERY,
                    index,
                    &mut iface,
                ) == 0
                {
                    if GetLastError() == 259 {
                        complete = true;
                    }
                    break;
                }
                enumerated += 1;
                // Two-call sizing for the device interface path.
                let mut needed: u32 = 0;
                SetupDiGetDeviceInterfaceDetailW(
                    devs,
                    &iface,
                    std::ptr::null_mut(),
                    0,
                    &mut needed,
                    std::ptr::null_mut(),
                );
                if needed == 0 || needed > 4096 {
                    continue;
                }
                let mut raw = vec![0u32; (needed as usize).div_ceil(4)];
                let detail = raw.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                // cbSize is the fixed header size, not the whole buffer.
                (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(
                    devs,
                    &iface,
                    detail,
                    needed,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) == 0
                {
                    continue;
                }
                let path_ptr = (*detail).DevicePath.as_ptr();
                let h = CreateFileW(
                    path_ptr,
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    std::ptr::null_mut(),
                );
                if h.is_null() || h == INVALID_HANDLE_VALUE {
                    continue;
                }
                let mut tag: u32 = 0;
                let mut got: u32 = 0;
                let ok = DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_TAG,
                    std::ptr::null(),
                    0,
                    &mut tag as *mut u32 as *mut _,
                    std::mem::size_of::<u32>() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                );
                if ok == 0 || tag == 0 || got < std::mem::size_of::<u32>() as u32 {
                    CloseHandle(h);
                    continue;
                }
                let mut info: BATTERY_INFORMATION = std::mem::zeroed();
                let mut q = BATTERY_QUERY_INFORMATION {
                    BatteryTag: tag,
                    InformationLevel: BatteryInformation,
                    AtRate: 0,
                };
                let ok = DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_INFORMATION,
                    &mut q as *mut _ as *const _,
                    std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                    &mut info as *mut _ as *mut _,
                    std::mem::size_of::<BATTERY_INFORMATION>() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                );
                if ok == 0
                    || got < std::mem::size_of::<BATTERY_INFORMATION>() as u32
                    || (info.Capabilities & BATTERY_CAPACITY_RELATIVE) != 0
                {
                    CloseHandle(h);
                    continue;
                }
                let mut wait = BATTERY_WAIT_STATUS {
                    BatteryTag: tag,
                    Timeout: 0,
                    PowerState: 0,
                    LowCapacity: 0,
                    HighCapacity: 0,
                };
                let mut status: BATTERY_STATUS = std::mem::zeroed();
                let ok = DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_STATUS,
                    &mut wait as *mut _ as *const _,
                    std::mem::size_of::<BATTERY_WAIT_STATUS>() as u32,
                    &mut status as *mut _ as *mut _,
                    std::mem::size_of::<BATTERY_STATUS>() as u32,
                    &mut got,
                    std::ptr::null_mut(),
                );
                CloseHandle(h);
                if ok == 0 || got < std::mem::size_of::<BATTERY_STATUS>() as u32 {
                    continue;
                }
                if status.Rate as u32 == BATTERY_UNKNOWN_RATE {
                    packs.push((None, None, false));
                    continue;
                }
                // Rate is mW: negative while discharging, positive
                // while charging. Sign, flag and a plausibility bound
                // must all agree (battery_rate_from_raw), so a stray
                // or corrupt rate never reads as a real one. A zero
                // rate with no flag is an idle pack, read fine.
                let discharging = status.PowerState & BATTERY_DISCHARGING != 0;
                let charging = status.PowerState & BATTERY_CHARGING != 0;
                let (d, c) = battery_rate_from_raw(status.Rate, discharging, charging);
                let readable = d.is_some() || c.is_some() || status.Rate == 0;
                packs.push((d, c, readable));
            }
            SetupDiDestroyDeviceInfoList(devs);
            if !complete {
                enumerated += 1;
            }
            while packs.len() < enumerated {
                packs.push((None, None, false));
            }
            aggregate_battery_rates(&packs)
        }
    }

    // ---------- power schemes ----------
    fn active_scheme() -> Option<Guid> {
        unsafe {
            let mut ptr: *mut Guid = std::ptr::null_mut();
            if PowerGetActiveScheme(std::ptr::null_mut(), &mut ptr) != 0 || ptr.is_null() {
                return None;
            }
            let g = *ptr;
            LocalFree(ptr as *mut _);
            // A zero GUID is not a plan; never let it become a
            // snapshot rollback target or an identity match.
            (!g.is_zero()).then_some(g)
        }
    }

    /// Plan friendly name, or None when it cannot be read.
    /// Unreadable is not unnamed: dedup decisions made on a
    /// guessed-empty name could delete or duplicate the wrong
    /// plan, so callers that decide must use this form.
    fn scheme_name_checked(g: &Guid) -> Option<String> {
        unsafe {
            let mut buf = vec![0u8; 512];
            let mut len = buf.len() as u32;
            let mut rc = ERROR_MORE_DATA;
            for _ in 0..4 {
                rc = PowerReadFriendlyName(
                    std::ptr::null_mut(),
                    g,
                    std::ptr::null(),
                    std::ptr::null(),
                    buf.as_mut_ptr(),
                    &mut len,
                );
                if rc != ERROR_MORE_DATA {
                    break;
                }
                if len as usize <= buf.len() || len > 8192 {
                    return None;
                }
                buf = vec![0u8; len as usize];
            }
            if rc != 0 || len as usize > buf.len() || !len.is_multiple_of(2) {
                return None;
            }
            let u16s: Vec<u16> = buf[..len as usize]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            let name = String::from_utf16_lossy(&u16s);
            // Exactly one terminator: stripping every trailing
            // NUL could make a different stored name read as a
            // mode plan name.
            Some(name.strip_suffix('\0').unwrap_or(&name).to_string())
        }
    }

    fn scheme_name(g: &Guid) -> String {
        scheme_name_checked(g).unwrap_or_default()
    }

    /// Every power scheme, or None when the enumeration cannot
    /// be proven complete: a non-end error, a short GUID entry,
    /// an unreadable name, a zero/duplicate-inconsistent GUID,
    /// or the cap. Dedup, rollback and exactly-two counting
    /// must never decide on a partial list; display callers use
    /// list_schemes and accept empty for unknown.
    fn list_schemes_checked() -> Option<Vec<(Guid, String)>> {
        let mut out: Vec<(String, String)> = Vec::new();
        unsafe {
            for i in 0..1024u32 {
                let mut buf = [0u8; 16];
                let mut len = 16u32;
                let rc = PowerEnumerate(
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    ACCESS_SCHEME,
                    i,
                    buf.as_mut_ptr(),
                    &mut len,
                );
                if rc == 259 {
                    // ERROR_NO_MORE_ITEMS: the clean end.
                    let valid = validate_scheme_list(out)?;
                    return Some(
                        valid
                            .into_iter()
                            .map(|(guid, name)| (Guid::parse(&guid), name))
                            .collect(),
                    );
                }
                if rc != 0 || len != 16 {
                    return None;
                }
                let g = std::ptr::read_unaligned(buf.as_ptr() as *const Guid);
                if g.is_zero() {
                    return None;
                }
                out.push((g.to_string(), scheme_name_checked(&g)?));
            }
        }
        None
    }

    fn list_schemes() -> Vec<(Guid, String)> {
        list_schemes_checked().unwrap_or_default()
    }

    fn read_power(scheme: &Guid, s: &PowerSetting) -> Option<(u32, u32)> {
        read_power_by_guid(scheme, &Guid::parse(s.subgroup), &Guid::parse(s.setting))
    }

    fn read_power_by_guid(scheme: &Guid, sub: &Guid, set: &Guid) -> Option<(u32, u32)> {
        unsafe {
            let (mut ac, mut dc) = (0u32, 0u32);
            let r1 = PowerReadACValueIndex(std::ptr::null_mut(), scheme, sub, set, &mut ac);
            let r2 = PowerReadDCValueIndex(std::ptr::null_mut(), scheme, sub, set, &mut dc);
            if r1 == 0 && r2 == 0 {
                Some((ac, dc))
            } else {
                None
            }
        }
    }

    fn write_power(scheme: &Guid, s: &PowerSetting) -> Result<(), String> {
        unsafe {
            let sub = Guid::parse(s.subgroup);
            let set = Guid::parse(s.setting);
            let r1 = PowerWriteACValueIndex(std::ptr::null_mut(), scheme, &sub, &set, s.ac);
            let r2 = PowerWriteDCValueIndex(std::ptr::null_mut(), scheme, &sub, &set, s.dc);
            if r1 == 0 && r2 == 0 {
                Ok(())
            } else {
                Err(format!("powrprof write AC={r1} DC={r2}"))
            }
        }
    }

    /// Write one mode's values into an existing plan without
    /// activating it: the kept other-mode plan stays current instead
    /// of holding a previous version's values. Same skip rules as the
    /// applied plan: absent class copies and absent optional rows are
    /// skips, anything else that fails is counted. Returns
    /// (written, failed).
    fn write_mode_values(
        plan: &Guid,
        mode: Mode,
        cfg: &Config,
        kind: ChassisKind,
    ) -> (usize, usize) {
        let (settings, _) = settings_for_chassis(mode, cfg, kind);
        let mut written = 0;
        let mut failed = 0;
        for s in &settings {
            if (s.class1 || s.class2) && read_power(plan, s).is_none() {
                continue;
            }
            match write_power(plan, s) {
                // Read back: a write Windows accepted but clamped or
                // dropped is not an updated plan.
                Ok(()) => match read_power(plan, s) {
                    Some((ac, dc)) if ac == s.ac && dc == s.dc => written += 1,
                    None if optional_absent(s) => {}
                    _ => failed += 1,
                },
                Err(_) => {
                    if !(optional_absent(s) && read_power(plan, s).is_none()) {
                        failed += 1;
                    }
                }
            }
        }
        (written, failed)
    }

    /// Create the missing other-mode plan from Balanced, name it and
    /// write its values, without activating it, so an apply always
    /// leaves exactly one Maximum and one Efficient. Returns
    /// (plan, values written, values failed, named).
    fn create_companion_plan(
        mode: Mode,
        cfg: &Config,
        kind: ChassisKind,
    ) -> Result<(Guid, usize, usize, bool), String> {
        let balanced = Guid::parse(BALANCED_GUID);
        let plan: Guid = unsafe {
            let mut dst: *mut Guid = std::ptr::null_mut();
            let rc = PowerDuplicateScheme(std::ptr::null_mut(), &balanced, &mut dst);
            if rc != 0 || dst.is_null() {
                return Err(format!("PowerDuplicateScheme error {rc}"));
            }
            let g = *dst;
            LocalFree(dst as *mut _);
            g
        };
        if plan.is_zero() {
            return Err("PowerDuplicateScheme returned the zero GUID".into());
        }
        let name_w = wide(&mode.plan_name());
        // Named means the name reads back, not just that the
        // write call returned success.
        let named = unsafe {
            PowerWriteFriendlyName(
                std::ptr::null_mut(),
                &plan,
                std::ptr::null(),
                std::ptr::null(),
                name_w.as_ptr() as *const u8,
                (name_w.len() * 2) as u32,
            ) == 0
        } && scheme_name_checked(&plan).as_deref() == Some(mode.plan_name().as_str());
        let (written, failed) = write_mode_values(&plan, mode, cfg, kind);
        Ok((plan, written, failed, named))
    }

    fn set_power_mode_vote(mode: Mode) -> Result<(), String> {
        // Windows 11 Power Mode API, resolved dynamically: absent on Win10.
        unsafe {
            // System32 only: a portable exe must never load a planted
            // powrprof.dll from its own folder, elevated or not.
            const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
            let dll = LoadLibraryExW(
                wide("powrprof.dll").as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if dll.is_null() {
                return Err("powrprof.dll load failed".into());
            }
            type SetMode = unsafe extern "system" fn(*const Guid) -> u32;
            // Resolve both exports and check for null before transmuting: a
            // null pointer is not a valid function pointer, and Windows 10
            // does not have these exports at all.
            let resolve = |name: &std::ffi::CStr| -> Option<SetMode> {
                // GetProcAddress returns Option in windows-sys 0.61: None means
                // the export does not exist on this Windows build.
                GetProcAddress(dll, name.as_ptr() as *const u8).map(|p| {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, SetMode>(p)
                })
            };
            let ac_fn = resolve(c"PowerSetUserConfiguredACPowerMode");
            let dc_fn = resolve(c"PowerSetUserConfiguredDCPowerMode");
            let guid = Guid::parse(match mode {
                Mode::Maximum => POWER_MODE_BEST_PERFORMANCE,
                Mode::Efficient => POWER_MODE_BEST_EFFICIENCY,
            });
            match (ac_fn, dc_fn) {
                (Some(a), Some(d)) => {
                    let (r1, r2) = (a(&guid), d(&guid));
                    FreeLibrary(dll);
                    if r1 == 0 && r2 == 0 {
                        Ok(())
                    } else {
                        Err(format!("Power Mode vote AC={r1} DC={r2}"))
                    }
                }
                _ => {
                    FreeLibrary(dll);
                    Err("Power Mode API absent (Windows 10): vote skipped".into())
                }
            }
        }
    }

    /// Do all readable values of `mode` match on `scheme`?
    fn mode_values_match(scheme: &Guid, mode: Mode, cfg: &Config, kind: ChassisKind) -> bool {
        settings_for_chassis(mode, cfg, kind)
            .0
            .iter()
            .all(|s| match read_power(scheme, s) {
                Some((ac, dc)) => ac == s.ac && dc == s.dc,
                None => optional_absent(s), // absent optional rows do not count as drift
            })
    }

    pub fn current_mode(cfg: &Config, kind: ChassisKind) -> CurrentMode {
        let Some(active) = active_scheme() else {
            return CurrentMode::Unknown;
        };
        let name = scheme_name(&active);
        // Identity by recorded GUID first: a renamed mode plan is
        // still that mode, and a user's own same-named plan is not
        // claimed when the snapshot recorded different GUIDs.
        let (recorded, has_created, active_recorded) = recorded_plan_identity(&active);
        if has_created
            && !active_recorded
            && (name == Mode::Maximum.plan_name() || name == Mode::Efficient.plan_name())
        {
            return CurrentMode::Unknown;
        }
        let max_match = (name == Mode::Maximum.plan_name() || recorded == Some(Mode::Maximum))
            && mode_values_match(&active, Mode::Maximum, cfg, kind);
        let eff_match = (name == Mode::Efficient.plan_name() || recorded == Some(Mode::Efficient))
            && mode_values_match(&active, Mode::Efficient, cfg, kind);
        classify_current_recorded(&name, recorded, max_match, eff_match)
    }

    // ---------- snapshot / rollback ----------
    /// (overlay GUID, subgroup GUID, setting GUID, previous AC/DC).
    type OverlayEntry = (String, String, String, Option<(u32, u32)>);

    #[derive(Clone, Serialize, Deserialize)]
    struct Snapshot {
        /// Mode whose apply created this backup ("Maximum"/"Efficient").
        #[serde(default)]
        mode: String,
        prev_active_guid: String,
        prev_active_name: String,
        registry: Vec<SnapshotEntry>,
        display_hz: u32,
        /// GUID of the plan this apply created. Rollback deletes exactly
        /// this plan and no other; empty in a legacy snapshot, where no
        /// plan is deleted at all.
        #[serde(default)]
        created_plan_guid: String,
        /// Every plan GUID this app created across re-applies that share
        /// this snapshot. Rollback deletes exactly these, no others.
        #[serde(default)]
        created_plan_guids: Vec<String>,
        /// Overlay processor values before the mirror, as
        /// (overlay GUID, subgroup GUID, setting GUID, previous AC/DC).
        /// A None previous value was absent and cannot be deleted through
        /// the power API, so it is reported instead of faked.
        #[serde(default)]
        overlay: Vec<OverlayEntry>,
        /// True when this snapshot was recovered automatically: a mode
        /// plan was active but the original backup was missing/unusable
        /// (new folder/version), so the baseline is the state as found
        /// and the rollback target is a known non-mode plan.
        #[serde(default)]
        recovered: bool,
        /// Plain-language recovery note shown in steps and rollback.
        #[serde(default)]
        recovery_note: String,
    }

    fn backup_path_for(mode_label: &str) -> PathBuf {
        backup_dir().join(format!("backup-{}.json", mode_label.to_ascii_lowercase()))
    }

    fn backup_pointer_path() -> PathBuf {
        backup_dir().join("last-backup.txt")
    }

    fn parse_snapshot(text: &str) -> Result<Snapshot, String> {
        // A BOM from a text editor is not corruption.
        let text = text.trim_start_matches('\u{feff}');
        let snap: Snapshot = serde_json::from_str(text).map_err(|e| e.to_string())?;
        // A snapshot is untrusted data: validate the label, GUIDs and every
        // registry entry against the allowlist before it can restore.
        validate_snapshot(
            &snap.mode,
            &snap.prev_active_guid,
            &snap.created_plan_guid,
            &snap.created_plan_guids,
            &snap.registry,
            snap.display_hz,
        )
        .map_err(|e| format!("Backup snapshot rejected: {e}. Nothing was rolled back."))?;
        if snap.overlay.len() > overlay_snapshot_cap() || snap.created_plan_guids.len() > 16 {
            return Err(
                "Backup snapshot rejected: it holds too many entries. Nothing was rolled back."
                    .into(),
            );
        }
        // Overlay entries may only name the processor settings this app
        // itself mirrors, in the processor subgroup of a known overlay.
        let processor_settings: Vec<&str> = [Mode::Maximum, Mode::Efficient]
            .iter()
            .flat_map(|m| power_settings(*m, &Config::default()))
            .filter(|setting| setting.subgroup == SUB_PROCESSOR_GUID)
            .map(|setting| setting.setting)
            .collect();
        for (overlay_guid, subgroup, setting, previous) in &snap.overlay {
            // Processor-setting values are percents, counts or
            // micro/milliseconds; anything past ten million is not a
            // value this app captured and is never written back.
            if let Some((ac, dc)) = previous {
                if *ac > 10_000_000 || *dc > 10_000_000 {
                    return Err(
                        "Backup snapshot rejected: overlay value out of range. Nothing was rolled back."
                            .into(),
                    );
                }
            }
            let overlay_ok = overlay_guid.eq_ignore_ascii_case(POWER_MODE_BEST_PERFORMANCE)
                || overlay_guid.eq_ignore_ascii_case(POWER_MODE_BEST_EFFICIENCY);
            if !overlay_ok
                || !subgroup.eq_ignore_ascii_case(SUB_PROCESSOR_GUID)
                || !processor_settings
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(setting))
            {
                return Err(
                    "Backup snapshot rejected: overlay entry is not recognised. Nothing was rolled back."
                        .into(),
                );
            }
        }
        Ok(snap)
    }

    fn load_snapshot() -> Result<(Snapshot, PathBuf), String> {
        // Only the snapshot a pointer names is valid. A per-mode backup file
        // left behind by an earlier apply is not a rollback target: rolling it
        // back would undo a different apply than the one the user sees.
        // Search the stable backup folder first, then the legacy
        // beside-the-exe folder (migration): a broken pointer in one
        // folder must never block a good backup in the other.
        let mut errors: Vec<String> = Vec::new();
        let dirs = backup_dirs();
        // A pointer anywhere means the legacy file is not a valid
        // target: falling through to it rolled back the wrong
        // baseline when the pointed snapshot was broken.
        let any_pointer = dirs.iter().any(|d| d.join("last-backup.txt").exists());
        for dir in &dirs {
            let pointer = dir.join("last-backup.txt");
            // Capped, BOM-tolerant read: a planted huge pointer or a
            // BOM from a text editor must not break the backup.
            match crate::update::read_small_text(&pointer, 1024) {
                Some(mode_label) => {
                    let label = mode_label.trim();
                    if label == "Maximum" || label == "Efficient" {
                        let path = dir.join(format!("backup-{}.json", label.to_ascii_lowercase()));
                        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
                            errors.push(
                                "Backup snapshot is implausibly large and was rejected.".into(),
                            );
                            continue;
                        }
                        match crate::update::read_small_text(&path, 1_000_000) {
                            Some(text) => match parse_snapshot(&text) {
                                Ok(snap) => {
                                    if !snap.mode.is_empty() && snap.mode != label {
                                        errors.push(format!(
                                            "Backup pointer names {label} but the snapshot is for {}.",
                                            snap.mode
                                        ));
                                        continue;
                                    }
                                    return Ok((snap, path));
                                }
                                Err(e) => errors.push(e),
                            },
                            None if !path.exists() => {
                                errors.push(format!(
                                    "The backup file named by the pointer is missing ({}).",
                                    path.display()
                                ));
                            }
                            None => errors.push("Backup could not be read.".into()),
                        }
                    } else if !label.is_empty() {
                        errors.push(format!(
                            "Backup pointer names '{label}', which is not a mode."
                        ));
                    }
                }
                None if pointer.exists() => {
                    errors.push("Backup pointer could not be read.".into());
                }
                None => {}
            }
            if any_pointer {
                continue;
            }
            // Legacy single backup from an older version, same folder.
            let legacy = dir.join("last-backup.json");
            if std::fs::metadata(&legacy).map(|m| m.len()).unwrap_or(0) > 1_000_000 {
                errors.push("Legacy backup snapshot is implausibly large and was rejected.".into());
            } else if let Some(text) = crate::update::read_small_text(&legacy, 1_000_000) {
                match parse_snapshot(&text) {
                    Ok(snap) => return Ok((snap, legacy)),
                    Err(e) => errors.push(e),
                }
            }
        }
        if errors.is_empty() {
            Err("No backup snapshot found yet. Apply a mode first.".into())
        } else {
            Err(format!("{} Nothing was rolled back.", errors.join(" ")))
        }
    }

    pub fn snapshot_usable() -> bool {
        load_snapshot().is_ok()
    }

    /// Recorded identity of a plan GUID from the usable snapshot:
    /// (mode when this GUID is the latest created plan, whether the
    /// snapshot recorded any created GUIDs, whether this GUID is
    /// among them). The singular GUID carries the snapshot's mode
    /// label; older list entries may be either mode, so their mode
    /// stays unknown rather than guessed.
    fn recorded_plan_identity(active: &Guid) -> (Option<Mode>, bool, bool) {
        let Ok((snap, _)) = load_snapshot() else {
            return (None, false, false);
        };
        let active_text = active.to_string();
        let mut guids = snap.created_plan_guids.clone();
        if !snap.created_plan_guid.is_empty() {
            guids.push(snap.created_plan_guid.clone());
        }
        let active_recorded = guids.iter().any(|g| g.eq_ignore_ascii_case(&active_text));
        let recorded = if snap.created_plan_guid.eq_ignore_ascii_case(&active_text) {
            match snap.mode.as_str() {
                "Maximum" => Some(Mode::Maximum),
                "Efficient" => Some(Mode::Efficient),
                _ => None,
            }
        } else {
            None
        };
        (recorded, !guids.is_empty(), active_recorded)
    }

    pub fn rollback_last() -> Result<String, String> {
        rollback_inner(false)
    }

    /// Roll back the snapshot. `keep_backup` is for an aborted
    /// apply: the restore runs, but the backup is not consumed, so
    /// a plan the restore could not delete (or a state the user
    /// wants to return to) is never stranded without its snapshot.
    /// A manual rollback consumes it as before.
    /// Delete a scheme and prove it is gone: a success return
    /// with the plan still enumerated is not a deletion.
    /// Unknown enumeration also fails the proof.
    fn delete_scheme_verified(guid: &Guid) -> bool {
        let rc = unsafe { PowerDeleteScheme(std::ptr::null_mut(), guid) };
        rc == 0
            && list_schemes_checked().is_some_and(|schemes| !schemes.iter().any(|(g, _)| g == guid))
    }

    fn rollback_inner(keep_backup: bool) -> Result<String, String> {
        // Elevation preflight before any mutation: a non-admin rollback
        // must not half-restore HKCU/display and then fail on HKLM.
        if !is_elevated() {
            return Err(
                "Rollback needs administrator rights, so nothing was changed. Use 'Relaunch as administrator', then roll back again."
                    .into(),
            );
        }
        let (snap, snap_path) = load_snapshot()?;
        // Scheme enumeration preflight, before any mutation: if
        // the plan list cannot be proven complete, rollback
        // could mistake the previous plan for deleted (falling
        // back to Balanced) or a created plan for already gone
        // (consuming the backup with the plan still present).
        let Some(schemes_before) = list_schemes_checked() else {
            return Err(
                "The power plan list could not be read completely, so nothing was changed. Try rollback again."
                    .into(),
            );
        };
        let mut notes = Vec::new();
        let mut restored = 0usize;
        let rollback_current_sid = current_user_sid();
        let rollback_interactive_sid = interactive_user_sid();
        for (hive_name, key, value, old) in &snap.registry {
            // A snapshot entry under another user's HKU hive is
            // never restored into that user: when the signed-in
            // SID is known and differs, keep the backup and name
            // it instead of writing across users.
            if !rollback_hive_allowed(
                hive_name,
                rollback_current_sid.as_deref(),
                rollback_interactive_sid.as_deref(),
            ) {
                notes.push(format!(
                    "registry {key}\\{value} targets a different user's hive ({hive_name}) and was not restored"
                ));
                continue;
            }
            // Per-app GPU strings and the DirectX global string
            // carry sibling tokens (Auto HDR, flip model, VRR)
            // the user may have changed after apply: restore
            // only the token this app set, never the whole
            // captured string over their newer siblings. A
            // non-text captured value is restored exactly.
            let expected: Result<Option<RegVal>, u32> = if key.eq_ignore_ascii_case(GPU_PREF_KEY) {
                match reg_read_ex(hive_name, key, value) {
                    Ok(current) => {
                        let current_text = match &current {
                            Some(RegVal::Str(t)) | Some(RegVal::ExpandStr(t)) => Some(t.as_str()),
                            _ => None,
                        };
                        if current.is_some() && current_text.is_none() {
                            Err(13)
                        } else if matches!(old, Some(v) if !matches!(v, RegVal::Str(_) | RegVal::ExpandStr(_)))
                            && !value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE)
                        {
                            Ok(old.clone())
                        } else {
                            let old_text = match old {
                                Some(RegVal::Str(t)) | Some(RegVal::ExpandStr(t)) => {
                                    Some(t.as_str())
                                }
                                _ => None,
                            };
                            // Type follows the captured value when
                            // one is present, else the current one:
                            // a REG_EXPAND_SZ string restored as
                            // REG_SZ loses %VAR% expansion, and the
                            // reverse invents expansion the
                            // original never had.
                            let expand = restore_expand_type(
                                old_text.is_some(),
                                matches!(old, Some(RegVal::ExpandStr(_))),
                                matches!(&current, Some(RegVal::ExpandStr(_))),
                            );
                            let wrap = |text: String| {
                                if expand {
                                    RegVal::ExpandStr(text)
                                } else {
                                    RegVal::Str(text)
                                }
                            };
                            Ok(if value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE) {
                                restore_directx_global(old_text, current_text).map(wrap)
                            } else {
                                gpu_pref_restore_value(old_text, current_text).map(wrap)
                            })
                        }
                    }
                    Err(e) => Err(e),
                }
            } else {
                Ok(old.clone())
            };
            let rc = expected.and_then(|expected| {
                let write_rc = match &expected {
                    Some(v) => reg_write(hive_name, key, value, v),
                    None => reg_delete_value(hive_name, key, value),
                };
                write_rc.and_then(|()| {
                    // Read back before counting it restored: a
                    // write Windows accepted but something
                    // overrode must keep the backup for a retry,
                    // not consume it on a claimed success. The
                    // drift comparison carries the GPU-0-absent
                    // and StartupApproved semantics.
                    let probe = RegWrite {
                        hive: hive_name.clone().into(),
                        key: key.clone(),
                        value: value.clone(),
                        val: expected,
                        label: format!("{key}\\{value}"),
                    };
                    if registry_drift(&[probe], &|h, k, v| reg_read_ex(h, k, v)).is_empty() {
                        Ok(())
                    } else {
                        Err(13)
                    }
                })
            });
            match rc {
                Ok(()) => restored += 1,
                Err(e) => notes.push(format!("registry {key}\\{value} restore error {e}")),
            }
        }
        // Restore the snapshotted overlay processor values.
        let mut overlay_restored = 0usize;
        let mut overlay_absent = 0usize;
        for (overlay_guid, subgroup, setting, previous) in &snap.overlay {
            match previous {
                Some((ac, dc)) => {
                    let parsed = (
                        Guid::parse_checked(overlay_guid),
                        Guid::parse_checked(subgroup),
                        Guid::parse_checked(setting),
                    );
                    match parsed {
                        (Some(overlay), Some(sub), Some(set)) => {
                            let r1 = unsafe {
                                PowerWriteACValueIndex(
                                    std::ptr::null_mut(),
                                    &overlay,
                                    &sub,
                                    &set,
                                    *ac,
                                )
                            };
                            let r2 = unsafe {
                                PowerWriteDCValueIndex(
                                    std::ptr::null_mut(),
                                    &overlay,
                                    &sub,
                                    &set,
                                    *dc,
                                )
                            };
                            if r1 == 0
                                && r2 == 0
                                && read_power_by_guid(&overlay, &sub, &set) == Some((*ac, *dc))
                            {
                                overlay_restored += 1;
                            } else {
                                notes.push(format!(
                                    "overlay value restore error AC={r1} DC={r2} or readback mismatch"
                                ));
                            }
                        }
                        _ => notes.push("overlay entry GUID does not parse".into()),
                    }
                }
                None => overlay_absent += 1,
            }
        }
        let mut display_note = String::new();
        if snap.display_hz > 0 {
            match set_refresh(snap.display_hz) {
                Ok(()) => {
                    let (actual, ..) = display_info();
                    display_note = if actual == snap.display_hz {
                        format!("Display restored to {} Hz.", snap.display_hz)
                    } else {
                        format!(
                            "Display rate {} Hz was set but the display reports {actual} Hz; left as is.",
                            snap.display_hz
                        )
                    };
                }
                // Non-fatal: a rate the panel no longer offers must not
                // block backup consumption forever.
                Err(e) => {
                    display_note = format!(
                        "Display rate {} Hz could not be restored ({e}); left as is.",
                        snap.display_hz
                    )
                }
            }
        }
        // Reactivate the previous plan, then verify it really is active.
        // If that plan was deleted since the snapshot, fall back to
        // Balanced instead of dead-ending every retry.
        let mut prev = Guid::parse_checked(&snap.prev_active_guid)
            .unwrap_or_else(|| Guid::parse(BALANCED_GUID));
        let mut prev_name = snap.prev_active_name.clone();
        if !schemes_before.iter().any(|(g, _)| *g == prev) {
            prev = Guid::parse(BALANCED_GUID);
            prev_name = format!(
                "Balanced (previous plan '{}' no longer exists)",
                snap.prev_active_name
            );
        }
        let rc = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &prev) };
        if rc != 0 {
            notes.push(format!(
                "reactivate previous plan '{}' error {rc}",
                prev_name
            ));
        } else if active_scheme() != Some(prev) {
            notes.push(format!(
                "previous plan '{}' did not become active",
                prev_name
            ));
        }
        // Delete only the exact plans this app created, by GUID, and
        // only when every restore above succeeded: on a partial
        // rollback the created plan stays, so retrying starts from the
        // same state the message describes. A legacy snapshot names no
        // created plan, so nothing is deleted for it.
        if notes.is_empty() {
            let mut created_guids: Vec<String> = snap.created_plan_guids.clone();
            if !snap.created_plan_guid.is_empty()
                && !created_guids.contains(&snap.created_plan_guid)
            {
                created_guids.push(snap.created_plan_guid.clone());
            }
            for guid_text in &created_guids {
                let Some(created) = Guid::parse_checked(guid_text) else {
                    notes.push(format!("created plan GUID {guid_text} does not parse"));
                    continue;
                };
                // Identity is the recorded GUID: a mode plan the
                // user renamed is still the plan this app created
                // and is deleted, instead of being orphaned forever
                // by a name check. The validator already refuses
                // built-in plans and the previous plan as created
                // GUIDs, and the active plan is never deleted.
                let exists = match list_schemes_checked() {
                    Some(schemes) => schemes.iter().any(|(g, _)| *g == created),
                    None => {
                        notes
                            .push("power plan list unreadable while deleting created plans".into());
                        continue;
                    }
                };
                let active = active_scheme().map(|g| g.to_string());
                if !plan_delete_allowed(active.as_deref(), guid_text) {
                    notes.push(
                        "created mode plan was not deleted because the active plan could not be proven different"
                            .into(),
                    );
                } else if exists && !delete_scheme_verified(&created) {
                    notes.push("delete created mode plan failed or it is still listed".into());
                }
            }
        }
        // Consumption before clearing GPU originals, and cleanup
        // failures after consumption are warnings, not a partial
        // rollback: once the snapshot is gone there is no backup
        // left to keep or retry, so the message must not claim
        // one. While the backup is kept (aborted apply, or a
        // snapshot that could not be removed) every failure stays
        // an error and the originals stay captured for the retry.
        let mut warnings: Vec<String> = Vec::new();
        if notes.is_empty() && !keep_backup {
            // Backup consumed: the Roll back button disables until the
            // next apply writes a fresh snapshot.
            // Only the consumed snapshot's pointer: another folder's
            // backup stays reachable.
            // Consumption must be proven, not assumed: a locked
            // snapshot left behind would keep Roll back enabled and
            // a second rollback would overwrite newer changes while
            // this one reported success.
            let pointer = snap_path
                .parent()
                .map(|parent| parent.join("last-backup.txt"));
            match consume_backup_snapshot(&snap_path, pointer.as_deref()) {
                Ok(Some(warning)) => warnings.push(warning),
                Ok(None) => {}
                Err(e) => notes.push(e),
            }
        }
        if notes.is_empty() {
            // Rollback restored the originals; drop their captures
            // so a later manual change is never undone by a stale
            // pre-first-apply value. Only after consumption is
            // proven (or the backup deliberately kept): clearing
            // first left a failed consumption claiming a kept
            // backup whose captures were already gone.
            let _guard = gpu_originals_lock();
            let mut map = load_gpu_pref_originals();
            let mut changed = false;
            for (hive_name, key, value, _) in &snap.registry {
                if key.eq_ignore_ascii_case(GPU_PREF_KEY)
                    && !value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE)
                {
                    let keyed = format!(
                        "{}|{}",
                        hive_name.to_ascii_lowercase(),
                        value.to_ascii_lowercase()
                    );
                    changed |= map.remove(&keyed).is_some();
                    if hive_name.eq_ignore_ascii_case("HKCU") {
                        changed |= map.remove(&value.to_ascii_lowercase()).is_some();
                    }
                }
            }
            if changed {
                if let Err(e) = save_gpu_pref_originals(&map) {
                    let msg = format!(
                        "GPU preference originals could not be cleared ({e}); a stale capture could undo a later manual change"
                    );
                    if keep_backup {
                        notes.push(msg);
                    } else {
                        warnings.push(msg);
                    }
                }
            }
        }
        if notes.is_empty() {
            // Only the consumed backup is removed; an unrelated legacy
            // file is not this rollback's to delete.
            Ok(format!(
                "Rolled back to plan '{}'. {restored} registry value(s) and {overlay_restored} overlay value(s) restored{}. {display_note}{}{} Not restored: the Windows Power Mode vote and any vendor profile state; re-apply a mode or pick a Power Mode in Windows Settings to reset the vote.",
                prev_name,
                if overlay_absent > 0 {
                    format!(" ({overlay_absent} overlay value(s) were absent before and cannot be deleted through the power API)")
                } else {
                    String::new()
                },
                if snap.recovered {
                    " This backup was recovered automatically, so registry/overlay values were restored to the state as found, not to before the first apply."
                } else {
                    ""
                },
                if snap.recovery_note.is_empty() {
                    String::new()
                } else {
                    format!(" {}", snap.recovery_note)
                }
            ) + &if warnings.is_empty() {
                String::new()
            } else {
                format!(" Warning: {}.", warnings.join("; "))
            })
        } else {
            Err(format!(
                "Rollback partial: {} of {} registry values restored, then: {}. The backup was kept so you can try again.",
                restored,
                snap.registry.len(),
                notes.join("; ")
            ))
        }
    }

    // ---------- registry mode layer ----------
    fn push_unique_ci(list: &mut Vec<String>, path: String) {
        if !list.iter().any(|p| p.eq_ignore_ascii_case(&path)) {
            list.push(path);
        }
    }

    /// GPU preference writes from generic discovery: browsers follow the
    /// Settings choice resolved per mode and power source (Smart by
    /// default: discrete in Maximum plugged in, integrated on battery),
    /// chat apps go to the integrated GPU in Efficient, launchers and
    /// games stay on the discrete GPU in both modes. Nothing is
    /// hardcoded to one person's apps:
    /// an entry is written only for an app that was actually found, and the
    /// user's own lists in the config are honoured on top.
    /// The global DirectX string holds several independent flags,
    /// so the planned one-flag value is merged into whatever is
    /// stored now before it is written or compared. Without this,
    /// applying a mode would erase the Auto HDR and variable
    /// refresh rate choices sharing the string, and drift would
    /// report a false mismatch forever after.
    fn resolve_directx_write(writes: &mut [RegWrite]) -> Result<(), String> {
        for w in writes.iter_mut() {
            if w.value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE) {
                // A read error or non-text value is not absent:
                // merging against a guessed-absent string would
                // erase sibling flags or overwrite another
                // tool's value.
                let current = match reg_read_ex(&w.hive, &w.key, &w.value) {
                    Ok(Some(RegVal::Str(s))) | Ok(Some(RegVal::ExpandStr(s))) => Some(s),
                    Ok(None) => None,
                    Ok(Some(_)) => {
                        return Err(format!(
                            "DirectX global settings in {} hold a non-text value another tool wrote",
                            w.hive
                        ));
                    }
                    Err(e) => {
                        return Err(format!(
                            "DirectX global settings in {} could not be read (error {e})",
                            w.hive
                        ));
                    }
                };
                w.val = Some(RegVal::Str(merge_directx_global_settings(
                    current.as_deref(),
                )));
            }
        }
        Ok(())
    }

    fn gpu_pref_writes(mode: Mode, cfg: &Config, hw: &Hardware) -> (Vec<RegWrite>, Vec<String>) {
        if !cfg.apply_gpu_preferences || !hw.has_discrete_gpu() {
            // One adapter: a per-app preference has nothing to choose
            // between, so nothing is written (as the scan promises).
            return (Vec::new(), Vec::new());
        }
        let key = GPU_PREF_KEY;
        let mut w: Vec<RegWrite> = Vec::new();
        let mut warnings = Vec::new();
        let discovered = discover_all_apps();
        let mut add = |path: &str, pref: u32, label: String| {
            if !w.iter().any(|x| x.value.eq_ignore_ascii_case(path)) {
                w.push(RegWrite {
                    hive: "HKCU".into(),
                    key: key.into(),
                    value: path.to_string(),
                    val: Some(RegVal::Str(format!("GpuPreference={pref};"))),
                    label,
                });
            }
        };
        // Preference 1 only means "integrated" when an integrated GPU
        // actually exists alongside the discrete one. Two discrete cards
        // get the system default, never a fake integrated pin.
        let real = real_gpus(&hw.gpus);
        let hybrid = real.iter().any(|g| is_integrated_gpu(g))
            && real
                .iter()
                .any(|g| is_discrete_gpu(g) || !is_integrated_gpu(g));
        // Apps the user added first: their choice beats every
        // category default for the same program. The path is
        // re-resolved on every apply (Update.exe and old app-*
        // folders move to the newest real exe, so a Discord update
        // never strands the preference on a dead version), and the
        // program is claimed by identity, not just exact path:
        // discovery finding the same app under another spelling
        // must not overwrite the user's word with a category
        // default (chat reset to system default in Maximum was
        // exactly that bug). A missing exe is named and skipped,
        // never written blind; the entry stays in Settings so a
        // reconnected drive just works on next apply.
        let mut claimed: Vec<String> = Vec::new();
        for app in &cfg.gpu_apps {
            let resolved = resolve_gpu_app_path(&app.path);
            for key in gpu_app_claim_keys(&app.path)
                .into_iter()
                .chain(gpu_app_claim_keys(&resolved))
            {
                if !claimed.contains(&key) {
                    claimed.push(key);
                }
            }
            if !is_exe_path(&resolved) {
                warnings.push(format!(
                    "{} is not a program (.exe) at {}, so no GPU preference was written for it.",
                    app.display_name(),
                    resolved
                ));
                continue;
            }
            if !Path::new(&resolved).is_file() {
                warnings.push(format!(
                    "{} was not found at {}, so no GPU preference was written for it. Remove it in Settings or fix the path.",
                    app.display_name(),
                    resolved
                ));
                continue;
            }
            if !resolved.eq_ignore_ascii_case(&app.path) {
                warnings.push(format!(
                    "{}: preference follows the real program at {resolved} (the added path was a launcher or an older version).",
                    app.display_name()
                ));
            }
            if let Some(pref) = app_gpu_pref(app.preference, mode, hw.on_ac, hybrid, true) {
                let name = gpu_pref_label(pref).to_ascii_lowercase();
                add(
                    &resolved,
                    pref,
                    format!("GPU preference {pref} ({name}, restart app): {resolved}"),
                );
            }
        }
        // Legacy name pins next: an explicit pin in the config beats
        // the category default for the same exe.
        for name in &cfg.high_performance_gpu_apps {
            let found = find_exe_candidates(name);
            if found.is_empty() {
                warnings.push(format!(
                    "{name} was not found in Program Files, LocalAppData Programs or the startup entries, so no discrete-GPU pin was written for it."
                ));
            }
            for p in found {
                if gpu_app_claim_keys(&p).iter().any(|k| claimed.contains(k)) {
                    continue;
                }
                add(&p, 2, format!("GPU preference 2 (discrete): {p}"));
            }
        }
        for app in &discovered {
            if gpu_app_claim_keys(&app.path)
                .iter()
                .any(|k| claimed.contains(k))
            {
                // The user added this program themselves; their
                // choice above already wrote its preference.
                continue;
            }
            if app.category.prefers_discrete() {
                add(
                    &app.path,
                    2,
                    format!("GPU preference 2 (discrete): {}", app.path),
                );
            } else if app.category == AppCategory::Browser {
                // Resolved from the current power source: Windows has
                // no AC/DC form for this preference, so re-applying
                // after a plug change is what moves it. The label
                // names the resolved value, never a promise.
                let pref = browser_gpu_pref(mode, cfg, hw.on_ac, hybrid);
                let name = match pref {
                    2 => "discrete",
                    1 => "integrated",
                    _ => "system default",
                };
                add(
                    &app.path,
                    pref,
                    format!("GPU preference {pref} ({name}): {}", app.path),
                );
            } else if mode == Mode::Efficient && hybrid {
                add(
                    &app.path,
                    1,
                    format!("GPU preference 1 (integrated): {}", app.path),
                );
            } else {
                // Maximum resets browsers/chat to the system default, so an
                // Efficient integrated pin never survives into Maximum.
                add(
                    &app.path,
                    0,
                    format!("GPU preference 0 (system default): {}", app.path),
                );
            }
        }
        (w, warnings)
    }

    /// Find an exe by name in the standard install roots and the startup
    /// entries. Generic: Program Files, Program Files (x86), LocalAppData
    /// Programs, plus any startup Run entry that names the exe. No drive
    /// letters or personal folders are assumed.
    fn find_exe_candidates(name: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let env = |k: &str| std::env::var(k).unwrap_or_default();
        // Startup Run entries first: an exact exe path, no disk walk needed.
        let lookup = |k: &str| std::env::var(k).ok();
        for hive_name in ["HKCU", "HKLM"] {
            let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
            for value in reg_value_names(hive_name, run) {
                if let Some(cmd) = reg_read_string(hive_name, run, &value) {
                    if let Some(exe) = extract_exe_path(&cmd, &lookup) {
                        let file = Path::new(&exe)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("");
                        if file.eq_ignore_ascii_case(name) && Path::new(&exe).is_file() {
                            push_unique_ci(&mut out, exe);
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            for root in [
                env("ProgramFiles"),
                env("ProgramFiles(x86)"),
                if env("LocalAppData").is_empty() {
                    String::new()
                } else {
                    format!("{}\\Programs", env("LocalAppData"))
                },
            ] {
                if root.is_empty() {
                    continue;
                }
                walk_for_exe(Path::new(&root), 3, name, &mut out, &mut 20_000);
                if !out.is_empty() {
                    break;
                }
            }
        }
        out.sort();
        out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        out.truncate(8);
        out
    }

    fn walk_for_exe(dir: &Path, depth: u32, name: &str, out: &mut Vec<String>, budget: &mut u32) {
        if depth == 0 || *budget == 0 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut subdirs = Vec::new();
        for e in entries.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let p = e.path();
            if p.is_dir() {
                subdirs.push(p);
            } else if p
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case(name))
                .unwrap_or(false)
            {
                push_unique_ci(out, p.display().to_string());
            }
        }
        for d in subdirs {
            walk_for_exe(&d, depth - 1, name, out, budget);
        }
    }

    // ---------- apply ----------
    fn registry_error_text(code: u32, w: &RegWrite) -> String {
        format!(
            "registry error {code} ({} {}){}",
            w.hive,
            w.key,
            if code == 5 {
                " - access denied, run as administrator"
            } else {
                ""
            }
        )
    }

    pub fn apply(
        mode: Mode,
        cfg: &Config,
        _hw_hint: &Hardware,
        progress: &mut dyn FnMut(String, f32),
    ) -> Report {
        let mut report = Report {
            mode: mode.label().into(),
            ..Default::default()
        };
        let step = |report: &mut Report, name: &str, ok: bool, detail: String| {
            report.steps.push(Step {
                name: name.into(),
                ok,
                detail,
                summary: false,
            });
        };
        // A summary step restates failures already named by leaf steps.
        let summary = |report: &mut Report, name: &str, ok: bool, detail: String| {
            report.steps.push(Step {
                name: name.into(),
                ok,
                detail,
                summary: true,
            });
        };
        progress(format!("Preparing {}...", mode.label()), 0.03);

        // Fresh hardware state at apply time: AC source, elevation, panel
        // rates may have changed since startup.
        let hw = detect_with_config(cfg);
        if mode == Mode::Maximum && hw.on_ac == Some(false) {
            report
                .manual
                .push("You are on battery: Maximum drains fast. Plug in for real maximum.".into());
            step(
                &mut report,
                "Power source",
                true,
                "On battery. Maximum was applied anyway at your confirmation.".into(),
            );
        }
        if !hw.elevated {
            // Hard block, not a partial apply: half-applied modes are worse
            // than a clear stop.
            step(&mut report, "Administrator", false,
                "Not running as administrator, so nothing was changed. Use 'Relaunch as administrator', then apply again.".into());
            report
                .manual
                .push("Relaunch as administrator, then apply the mode again.".into());
            report.finished_at = now_string();
            progress("Blocked: administrator required".into(), 1.0);
            return report;
        }

        // 1. Backup snapshot before changing anything. Abort if the previous
        //    plan or any registry value cannot be read: an incomplete backup
        //    would make rollback destructive.
        let prev = match active_scheme() {
            Some(g) => g,
            None => {
                step(
                    &mut report,
                    "Backup snapshot",
                    false,
                    "The active power plan could not be read. Aborted, nothing changed.".into(),
                );
                report.finished_at = now_string();
                return report;
            }
        };
        let Some(prev_name) = scheme_name_checked(&prev) else {
            step(
                &mut report,
                "Backup snapshot",
                false,
                "The active power plan's name could not be read. Aborted, nothing changed.".into(),
            );
            report.finished_at = now_string();
            return report;
        };
        // The complete plan list, proven before anything changes:
        // backup recovery and dedup decisions on a partial list
        // could strand rollback or delete the wrong plan.
        let Some(schemes_checked) = list_schemes_checked() else {
            step(
                &mut report,
                "Backup snapshot",
                false,
                "The power plan list could not be read completely. Aborted, nothing changed."
                    .into(),
            );
            report.finished_at = now_string();
            return report;
        };
        report.prev_plan_name = prev_name.clone();
        report.prev_plan_guid = prev.to_string();
        let (edge_major, edge_detail) = edge_info();
        let gpu_hives = gpu_pref_target_hives();
        // The global DirectX string is per-user like the per-app
        // preferences: expand it to the signed-in user's hive too,
        // then merge each copy against that hive's current string.
        let mut reg_plan = expand_directx_global_writes(
            registry_plan(mode, cfg, edge_major, browser_presence(&hw.discovered_apps)),
            &gpu_hives,
        );
        if let Err(e) = resolve_directx_write(&mut reg_plan) {
            step(
                &mut report,
                "Backup snapshot",
                false,
                format!("{e}. Aborted, nothing changed."),
            );
            report.finished_at = now_string();
            return report;
        }
        let startup = startup_writes(mode, cfg, &|hive_name, run, app| {
            reg_read(hive_name, run, app).is_some()
        });
        let (gpu, gpu_warnings) = gpu_pref_writes(mode, cfg, &hw);
        // Expand to every target hive BEFORE snapshot/write/readback
        // so the signed-in user's HKU copy is snapshotted, drift-
        // checked and rolled back exactly like HKCU.
        let gpu = expand_gpu_pref_writes(gpu, &gpu_hives);
        // Re-applying while one of this app's mode plans is active must
        // preserve the original snapshot: rollback still lands on the state
        // before the first apply, not on the mode being replaced. If that
        // snapshot is missing/unusable here (new folder or version, backup
        // deleted), self-heal instead of dead-ending: snapshot the current
        // state as the baseline and roll back to a known non-mode plan.
        // Identity by recorded GUID first, name second (renamed
        // mode plans and same-named user plans both handled).
        let (loaded_any, load_error) = match load_snapshot() {
            Ok((snap, _)) => (Some(snap), String::new()),
            Err(e) => (None, e),
        };
        let created_guids: Vec<String> = loaded_any
            .as_ref()
            .map(|snap| {
                let mut guids = snap.created_plan_guids.clone();
                if !snap.created_plan_guid.is_empty() {
                    guids.push(snap.created_plan_guid.clone());
                }
                guids
            })
            .unwrap_or_default();
        let prev_is_mode_plan = active_is_mode_plan(
            &prev.to_string(),
            &prev_name,
            &created_guids,
            loaded_any.is_some(),
        );
        let loaded = if prev_is_mode_plan { loaded_any } else { None };
        let schemes: Vec<(String, String)> = schemes_checked
            .iter()
            .map(|(g, name)| (g.to_string(), name.clone()))
            .collect();
        let mut recovery: Option<(String, String, String)> = None;
        let preserving = match plan_backup(prev_is_mode_plan, loaded.is_some(), &schemes) {
            BackupPlan::Fresh => None,
            BackupPlan::Preserve => loaded,
            BackupPlan::Recover {
                target_guid,
                target_name,
            } => {
                let note = format!(
                    "Recovered automatically: '{}' was active but its backup was not usable in this folder ({load_error}) Current registry, overlay and display state was snapshotted as the baseline and rollback will return to '{}'. The state before the first apply cannot be restored from here, and the old mode plan is left in place.",
                    prev_name, target_name
                );
                step(&mut report, "Backup recovery", true, note.clone());
                report.manual.push(format!(
                    "Backup recovered automatically. Rollback returns to '{}' with the registry/overlay state as found; it cannot restore the state before the first apply.",
                    target_name
                ));
                recovery = Some((target_guid, target_name, note));
                None
            }
            BackupPlan::Abort { reason } => {
                step(&mut report, "Backup snapshot", false, reason);
                report.finished_at = now_string();
                return report;
            }
        };
        let snap = match preserving {
            Some(mut original) => {
                original.mode = mode.label().into();
                // Merge coverage for writes this apply adds that the
                // original snapshot never saw (mode switch, new apps):
                // their current values are still the pre-apply values.
                for w in reg_plan.iter().chain(startup.iter()).chain(gpu.iter()) {
                    let known = original.registry.iter().any(|(h, k, v, _)| {
                        h.eq_ignore_ascii_case(&w.hive)
                            && k.eq_ignore_ascii_case(&w.key)
                            && v.eq_ignore_ascii_case(&w.value)
                    });
                    if !known {
                        match snapshot_old_value(w) {
                            Ok(old) => original.registry.push((
                                w.hive.to_string(),
                                w.key.clone(),
                                w.value.clone(),
                                old,
                            )),
                            Err(e) => {
                                step(&mut report, "Backup snapshot", false, format!(
                                    "Registry value {} {}\\{} could not be read (error {e}), so a safe backup is impossible. Aborted, nothing changed.",
                                    w.hive, w.key, w.value
                                ));
                                report.finished_at = now_string();
                                return report;
                            }
                        }
                    }
                }
                // Cover both overlays: switching modes mirrors into the
                // other overlay, which the original snapshot may lack.
                let (settings_now, _) = settings_for_chassis(mode, cfg, hw.machine_kind());
                for overlay_guid in [POWER_MODE_BEST_PERFORMANCE, POWER_MODE_BEST_EFFICIENCY] {
                    let overlay = Guid::parse(overlay_guid);
                    for setting in settings_now
                        .iter()
                        .filter(|setting| setting.subgroup == SUB_PROCESSOR_GUID)
                    {
                        let known = original.overlay.iter().any(|(o, sub, set, _)| {
                            o.eq_ignore_ascii_case(overlay_guid)
                                && sub.eq_ignore_ascii_case(setting.subgroup)
                                && set.eq_ignore_ascii_case(setting.setting)
                        });
                        if !known {
                            original.overlay.push((
                                overlay_guid.to_string(),
                                setting.subgroup.to_string(),
                                setting.setting.to_string(),
                                read_power(&overlay, setting),
                            ));
                        }
                    }
                }
                original
            }
            None => {
                let mut snapshot_registry = Vec::new();
                for w in reg_plan.iter().chain(startup.iter()).chain(gpu.iter()) {
                    match snapshot_old_value(w) {
                        Ok(old) => snapshot_registry.push((
                            w.hive.to_string(),
                            w.key.clone(),
                            w.value.clone(),
                            old,
                        )),
                        Err(e) => {
                            step(&mut report, "Backup snapshot", false, format!(
                                "Registry value {} {}\\{} could not be read (error {e}), so a safe backup is impossible. Aborted, nothing changed.",
                                w.hive, w.key, w.value
                            ));
                            report.finished_at = now_string();
                            return report;
                        }
                    }
                }
                // Snapshot the overlay processor values the mirror will
                // overwrite, so rollback restores them too. Mirroring
                // without a snapshot was the unsafe option; this is why the
                // mirror stays.
                // Recovery baselines both overlays (the state as found may
                // carry either mode's mirror); a fresh apply only needs
                // the overlay it is about to mirror into.
                let overlay_guids: Vec<&str> = if recovery.is_some() {
                    vec![POWER_MODE_BEST_PERFORMANCE, POWER_MODE_BEST_EFFICIENCY]
                } else {
                    vec![match mode {
                        Mode::Maximum => POWER_MODE_BEST_PERFORMANCE,
                        Mode::Efficient => POWER_MODE_BEST_EFFICIENCY,
                    }]
                };
                let (settings_now, _) = settings_for_chassis(mode, cfg, hw.machine_kind());
                let mut overlay_snapshot: Vec<OverlayEntry> = Vec::new();
                for overlay_guid in overlay_guids {
                    let overlay = Guid::parse(overlay_guid);
                    for setting in settings_now
                        .iter()
                        .filter(|setting| setting.subgroup == SUB_PROCESSOR_GUID)
                    {
                        overlay_snapshot.push((
                            overlay_guid.to_string(),
                            setting.subgroup.to_string(),
                            setting.setting.to_string(),
                            read_power(&overlay, setting),
                        ));
                    }
                }
                let (target_guid, target_name, recovery_note) = match &recovery {
                    Some((guid, name, note)) => (guid.clone(), name.clone(), note.clone()),
                    None => (prev.to_string(), prev_name.clone(), String::new()),
                };
                Snapshot {
                    mode: mode.label().into(),
                    prev_active_guid: target_guid.clone(),
                    prev_active_name: target_name,
                    registry: snapshot_registry,
                    display_hz: hw.display_current_hz,
                    created_plan_guid: String::new(),
                    // The baseline is fresh, but plans a usable
                    // earlier snapshot recorded creating are still
                    // this app's: carry them so dedup keeps exactly
                    // two instead of orphaning them as unrecorded
                    // same-named plans after a manual plan switch.
                    created_plan_guids: carry_created_guids(&created_guids, &target_guid),
                    overlay: overlay_snapshot,
                    recovered: recovery.is_some(),
                    recovery_note,
                }
            }
        };
        let backup_file = backup_path_for(mode.label());
        // The snapshot must pass its own loader before anything is
        // written: a captured value the validator rejects (wrong
        // type from a tweak tool, over-long string, merge growth)
        // would otherwise apply cleanly and lose rollback forever.
        let snapshot_result = serde_json::to_string_pretty(&snap)
            .map_err(|e| e.to_string())
            .and_then(|t| {
                if t.len() > 1_000_000 {
                    return Err(
                        "Backup snapshot is implausibly large and was rejected.".to_string()
                    );
                }
                parse_snapshot(&t).map(|_| t)
            })
            .and_then(|t| write_atomic(&backup_file, &t))
            .and_then(|()| write_atomic(&backup_pointer_path(), mode.label()));
        match snapshot_result {
            Ok(()) => {
                report.backup_path = Some(backup_file.display().to_string());
                step(
                    &mut report,
                    "Backup snapshot",
                    true,
                    if snap.recovered {
                        format!(
                            "Recovered baseline saved to {}: {} registry values + {} overlay values as found. Rollback returns to '{}'.",
                            backup_file.display(), snap.registry.len(), snap.overlay.len(), snap.prev_active_name
                        )
                    } else {
                        format!(
                            "Previous plan '{}' + {} registry values + {} overlay values saved to {}. Rollback restores them.",
                            snap.prev_active_name, snap.registry.len(), snap.overlay.len(), backup_file.display()
                        )
                    },
                );
            }
            Err(e) => {
                step(
                    &mut report,
                    "Backup snapshot",
                    false,
                    format!("{e}. Aborted, nothing changed."),
                );
                report.finished_at = now_string();
                return report;
            }
        }
        progress("Backup saved".into(), 0.10);

        // Abort helper: roll back and record honestly whether it
        // worked. The backup is kept, not consumed: consuming it on
        // an aborted apply stranded any mode plan the restore could
        // not delete with no snapshot left to retry from.
        macro_rules! abort {
            () => {{
                // Every abort here is pre-activation: the new plan
                // never took effect and no registry/display value
                // changed yet. Full rollback would destroy the
                // currently working mode (restoring pre-first-apply
                // state and deleting both mode plans) for a failure
                // that changed nothing. Delete only the plan this
                // apply created, keep the current mode and backup.
                let mut cleanup_note = String::new();
                if let Some(created) = Guid::parse_checked(&report.plan_guid) {
                    // Fail closed: delete only when the active
                    // plan was read and is a different plan. An
                    // unreadable active plan must not turn into a
                    // deletion attempt against the running plan.
                    let active = active_scheme().map(|g| g.to_string());
                    if plan_delete_allowed(active.as_deref(), &created.to_string()) {
                        if !delete_scheme_verified(&created) {
                            cleanup_note = format!(
                                " The plan this apply created ({created}) could not be deleted; delete it in Windows power settings if it is still listed."
                            );
                        }
                    } else {
                        cleanup_note = format!(
                            " The plan this apply created ({created}) was left in place because the active plan could not be proven different; delete it in Windows power settings if it is still listed."
                        );
                    }
                }
                report.aborted_pre_activation = true;
                report.rollback_detail = format!(
                    "Apply aborted before activation; the current mode was left untouched.{cleanup_note}"
                );
                report.finished_at = now_string();
                progress("Aborted, current mode kept".into(), 1.0);
                return report;
            }};
        }

        // 2. Rebuild the mode plan fresh from Balanced. Balanced-derived
        //    plans activate reliably on Modern Standby laptops, where
        //    High Performance-derived plans often do not.
        let balanced = Guid::parse(BALANCED_GUID);
        // Old mode plans stay until the fresh plan is active: the
        // duplicate cleanup after activation removes recorded
        // duplicates, so the machine ends with exactly one recorded
        // Maximum and one recorded Efficient instead of one more
        // plan per apply. Same-named plans never recorded as
        // created here are left alone (see 4b).
        let plan: Guid = unsafe {
            let mut dst: *mut Guid = std::ptr::null_mut();
            let rc = PowerDuplicateScheme(std::ptr::null_mut(), &balanced, &mut dst);
            if rc != 0 || dst.is_null() {
                step(
                    &mut report,
                    "Create plan",
                    false,
                    format!("PowerDuplicateScheme error {rc}."),
                );
                abort!();
            }
            let g = *dst;
            LocalFree(dst as *mut _);
            g
        };
        if plan.is_zero() {
            step(
                &mut report,
                "Create plan",
                false,
                "PowerDuplicateScheme returned the zero GUID.".into(),
            );
            abort!();
        }
        report.plan_guid = plan.to_string();
        // Record the exact created plan in the snapshot before any value
        // writes, so rollback deletes this plan and no other.
        {
            let mut snap_now = snap.clone();
            // Prune GUIDs of plans already deleted: keeping them forever
            // eventually trips the snapshot entry cap and invalidates
            // the app's own backup.
            // Prune only on a proven-complete list: pruning on a
            // partial list would drop recorded plans that still
            // exist and orphan them as unrecorded duplicates.
            let existing: Option<Vec<String>> = list_schemes_checked()
                .map(|schemes| schemes.iter().map(|(g, _)| g.to_string()).collect());
            if let Some(existing) = &existing {
                snap_now
                    .created_plan_guids
                    .retain(|g| existing.iter().any(|e| e.eq_ignore_ascii_case(g)));
            }
            if !snap_now.created_plan_guid.is_empty()
                && existing.as_ref().is_none_or(|existing| {
                    existing
                        .iter()
                        .any(|e| e.eq_ignore_ascii_case(&snap_now.created_plan_guid))
                })
            {
                let recorded = snap_now.created_plan_guid.clone();
                push_guid_ci(&mut snap_now.created_plan_guids, &recorded);
            }
            snap_now.created_plan_guid = plan.to_string();
            push_guid_ci(&mut snap_now.created_plan_guids, &plan.to_string());
            // The loader caps created GUIDs at 16: past that, delete
            // the oldest recorded plans that are not active (they are
            // this app's own creations) instead of writing a snapshot
            // its own loader would reject. A plan that cannot be
            // deleted (it is active, the active plan is unreadable,
            // or deletion fails) stays recorded: untracking a plan
            // that still exists orphans it as an unrecorded
            // duplicate nothing later touches. If deleting every
            // eligible plan still cannot meet the cap, abort the
            // apply with the record (and the earlier backup) intact
            // rather than publish an invalid snapshot or drop a
            // recorded plan. Plans already deleted above stay in
            // the earlier backup, where rollback checks existence.
            while snap_now.created_plan_guids.len() > 16 {
                let active = active_scheme().map(|g| g.to_string());
                let candidates = cap_prune_candidates(
                    &snap_now.created_plan_guids,
                    active.as_deref(),
                    &plan.to_string(),
                );
                let mut pruned = false;
                for candidate in &candidates {
                    // Re-prove against the active plan at deletion
                    // time: it may have switched since the list was
                    // built, and the candidate text may be padded.
                    let active_now = active_scheme().map(|g| g.to_string());
                    let deleted = plan_delete_allowed(active_now.as_deref(), candidate)
                        && Guid::parse_checked(candidate)
                            .is_some_and(|guid| delete_scheme_verified(&guid));
                    if deleted {
                        if let Some(position) = snap_now
                            .created_plan_guids
                            .iter()
                            .position(|g| same_guid(g, candidate))
                        {
                            snap_now.created_plan_guids.remove(position);
                        }
                        pruned = true;
                        break;
                    }
                }
                if !pruned {
                    step(
                        &mut report,
                        "Remove old plan",
                        false,
                        format!(
                            "{} recorded mode plans exceed the backup's 16-plan limit and none of the excess could be deleted (the active plan may be among them or unreadable). Nothing was untracked; delete duplicate mode plans in Windows power settings, then apply again.",
                            snap_now.created_plan_guids.len()
                        ),
                    );
                    abort!();
                }
            }
            // Same gate as the first snapshot write: size + own-loader
            // validation before anything is published, so the rewrite
            // can never replace a valid backup with an invalid one.
            let recorded = serde_json::to_string_pretty(&snap_now)
                .map_err(|e| e.to_string())
                .and_then(|t| {
                    if t.len() > 1_000_000 {
                        return Err(
                            "Backup snapshot is implausibly large and was rejected.".to_string()
                        );
                    }
                    parse_snapshot(&t).map(|_| t)
                })
                .and_then(|t| write_atomic(&backup_file, &t));
            if let Err(e) = recorded {
                // The new plan is not recorded anywhere: delete it
                // now rather than orphan an unnamed Balanced copy.
                // The abort path retries and names it if it stays.
                let active = active_scheme().map(|g| g.to_string());
                if plan_delete_allowed(active.as_deref(), &plan.to_string()) {
                    let _ = delete_scheme_verified(&plan);
                }
                step(
                    &mut report,
                    "Backup snapshot",
                    false,
                    format!("Created plan could not be recorded in the backup: {e}"),
                );
                abort!();
            }
        }
        let name_w = wide(&mode.plan_name());
        let rc = unsafe {
            PowerWriteFriendlyName(
                std::ptr::null_mut(),
                &plan,
                std::ptr::null(),
                std::ptr::null(),
                name_w.as_ptr() as *const u8,
                (name_w.len() * 2) as u32,
            )
        };
        if rc != 0 || scheme_name_checked(&plan).as_deref() != Some(mode.plan_name().as_str()) {
            step(&mut report, "Name plan", false, format!(
                "PowerWriteFriendlyName error {rc} or the name did not read back: the plan works but may have no name; mode detection uses the recorded plan GUID instead."
            ));
        }
        step(
            &mut report,
            "Create plan",
            true,
            format!(
                "{} ({}) rebuilt fresh from Balanced",
                mode.plan_name(),
                plan
            ),
        );
        progress("Plan created".into(), 0.18);

        // 3. Write all power values. Class-1 (P-core) copies that are absent
        //    on this CPU are skipped; on a hybrid CPU a read error is named.
        let (settings, skipped_rows) = settings_for_chassis(mode, cfg, hw.machine_kind());
        if !skipped_rows.is_empty() {
            step(
                &mut report,
                "Machine class",
                true,
                format!(
                    "{}: {} laptop-only setting(s) skipped with a reason (no battery or lid).",
                    hw.machine_kind().label(),
                    skipped_rows.len()
                ),
            );
            for line in &skipped_rows {
                report.verify.push(line.clone());
            }
        }
        let total = settings.len().max(1) as f32;
        let mut skipped_class1 = 0;
        let mut skipped_class2 = 0;
        let mut skipped_optional = 0;
        for (i, s) in settings.iter().enumerate() {
            if (s.class1 || s.class2) && read_power(&plan, s).is_none() {
                if s.class2 {
                    skipped_class2 += 1;
                } else {
                    skipped_class1 += 1;
                }
                if s.class1 && hw.hybrid_cpu_hint {
                    report.verify.push(format!(
                        "{}: unreadable on a hybrid CPU (expected present); skipped this write",
                        s.name
                    ));
                }
                continue;
            }
            if let Err(e) = write_power(&plan, s) {
                if optional_absent(s) && read_power(&plan, s).is_none() {
                    // Optional row this machine does not expose: the
                    // write was attempted (it creates the value on
                    // systems that allow it) and absence is a skip,
                    // never an apply error re-applying cannot fix.
                    skipped_optional += 1;
                } else {
                    step(&mut report, &format!("Power: {}", s.name), false, e);
                }
            }
            progress(
                format!("Writing power values ({}/{})", i + 1, settings.len()),
                0.18 + 0.22 * (i as f32 + 1.0) / total,
            );
        }
        if skipped_class1 > 0 {
            step(&mut report, "P-core copies", true, format!(
                "{skipped_class1} class-1 settings absent on this CPU (non-hybrid): skipped, not a failure."
            ));
        }
        if skipped_optional > 0 {
            step(&mut report, "Optional settings", true, format!(
                "{skipped_optional} optional settings absent on this system: skipped, not a failure."
            ));
        }
        if skipped_class2 > 0 {
            step(&mut report, "Class-2 copies", true, format!(
                "{skipped_class2} class-2 settings absent on this system (Windows 10): skipped, not a failure."
            ));
        }

        // 4. Activate (writes only take effect after re-activation), verify.
        let rc = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &plan) };
        if rc != 0 {
            step(
                &mut report,
                "Activate plan",
                false,
                format!("PowerSetActiveScheme error {rc}."),
            );
            abort!();
        }
        if active_scheme() != Some(plan) {
            // PowerSetActiveScheme reported success, so the new
            // plan may in fact be active and only the readback
            // failed. That is not a pre-activation abort: restore
            // the previous plan and verify it before claiming the
            // current mode was kept. If that cannot be proven,
            // keep the new plan and the backup and say so.
            let restore_rc = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &prev) };
            if restore_rc == 0 && active_scheme() == Some(prev) {
                step(
                    &mut report,
                    "Activate plan",
                    false,
                    "Windows did not make the new plan active; the previous plan was restored and verified."
                        .into(),
                );
                abort!();
            }
            // restore_rc == 0 here means the restore call succeeded
            // and only the readback failed to confirm it: naming
            // "(error 0)" would invent a failure code.
            let restore_detail = if restore_rc == 0 {
                "the restore reported success but the active plan could not be read back as the previous plan".to_string()
            } else {
                format!("restore error {restore_rc}")
            };
            step(
                &mut report,
                "Activate plan",
                false,
                format!(
                    "Windows did not confirm the new plan active, and the previous plan could not be restored and verified ({restore_detail}). The new plan and the backup were kept; check the active plan in Windows power settings, then apply a mode or roll back."
                ),
            );
            report.rollback_detail =
                "Activation could not be verified and the previous plan could not be restored and verified; the new plan and the backup were kept."
                    .into();
            report.finished_at = now_string();
            progress("Activation unverified; backup kept".into(), 1.0);
            return report;
        }
        step(
            &mut report,
            "Activate plan",
            true,
            format!("{} active", mode.plan_name()),
        );
        progress("Plan active".into(), 0.46);

        // 4b. Exactly two recorded mode plans. Identity is the
        //     recorded created GUID, never the name: recorded
        //     duplicates of either mode go, one recorded other-mode
        //     plan is kept and updated in place (or created when
        //     none is recorded), and a same-named plan this app
        //     never recorded creating is left untouched and warned
        //     about, never adopted/overwritten/deleted. The
        //     snapshot is rewritten and validated before any
        //     deletion, retargeted first when the rollback target
        //     is itself a recorded duplicate being removed, so
        //     rollback always lands on a plan that still exists.
        {
            let other = mode.other();
            // Dedup decisions need the proven-complete list. On
            // an unreadable list: no companion creation, no
            // snapshot rewrite dropping recorded plans, no
            // deletions; the mode is active and cleanup retries
            // on the next apply.
            let schemes_checked_now = list_schemes_checked();
            let list_unreadable = schemes_checked_now.is_none();
            let schemes_now: Vec<(String, String)> = schemes_checked_now
                .unwrap_or_default()
                .iter()
                .map(|(g, name)| (g.to_string(), name.clone()))
                .collect();
            let mut recorded: Vec<String> = snap.created_plan_guids.clone();
            if !snap.created_plan_guid.is_empty()
                && !recorded
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&snap.created_plan_guid))
            {
                recorded.push(snap.created_plan_guid.clone());
            }
            let active_text = active_scheme().map(|g| g.to_string());
            let (dedup_schemes, unrecorded_mode_named) =
                dedup_input_schemes(&schemes_now, &recorded, &plan.to_string());
            let dedup = plan_dedup(
                &dedup_schemes,
                mode,
                &plan.to_string(),
                active_text.as_deref(),
                &recorded,
                &snap.prev_active_guid,
            );
            let mut notes: Vec<String> = Vec::new();
            let mut cleanup_failed = false;
            let mut other_keeper: Option<Guid> = dedup.keep(other).and_then(Guid::parse_checked);
            let mut companion_created = false;
            if list_unreadable {
                cleanup_failed = true;
                notes.push(
                    "the power plan list could not be read completely, so duplicate cleanup was skipped"
                        .into(),
                );
            }
            if other_keeper.is_none() && !list_unreadable {
                match create_companion_plan(other, cfg, hw.machine_kind()) {
                    Ok((guid, written, failed, named)) => {
                        other_keeper = Some(guid);
                        companion_created = true;
                        notes.push(format!(
                            "{} created from Balanced ({written} values written{})",
                            other.plan_name(),
                            if failed > 0 {
                                format!(", {failed} could not be written")
                            } else {
                                String::new()
                            }
                        ));
                        if failed > 0 || !named {
                            cleanup_failed = true;
                            if !named {
                                notes.push(format!(
                                    "the new {} plan could not be named",
                                    other.plan_name()
                                ));
                            }
                        }
                    }
                    Err(e) => {
                        cleanup_failed = true;
                        notes.push(format!("{} could not be created ({e})", other.plan_name()));
                    }
                }
            }
            let (final_prev_guid, final_prev_name) = dedup
                .rollback_target
                .clone()
                .unwrap_or_else(|| (snap.prev_active_guid.clone(), snap.prev_active_name.clone()));
            let mut snap_final = snap.clone();
            snap_final.mode = mode.label().into();
            snap_final.prev_active_guid = final_prev_guid.clone();
            snap_final.prev_active_name = final_prev_name.clone();
            if dedup.rollback_target.is_some() {
                snap_final.recovery_note = format!(
                    "{} Rollback returns to '{}' because the previous plan was a duplicate mode plan that was removed.",
                    snap_final.recovery_note, final_prev_name
                )
                .trim()
                .to_string();
            }
            snap_final.created_plan_guid = plan.to_string();
            snap_final.created_plan_guids = vec![plan.to_string()];
            if let Some(keeper) = other_keeper {
                // A keeper that is also the rollback target (the plan
                // that was active before this apply) is never recorded
                // as created: rollback returns to it untouched, and
                // the snapshot validator refuses that overlap anyway.
                if !keeper.to_string().eq_ignore_ascii_case(&final_prev_guid) {
                    snap_final.created_plan_guids.push(keeper.to_string());
                }
            }
            // Pre-cleanup record, in batches: pair + failures so
            // far + the next batch of duplicates about to be
            // deleted, published before that batch runs. Publishing
            // only the pair first orphaned the duplicates if the
            // app died before deletion finished, and recording
            // every duplicate at once overflowed the snapshot's
            // 16-GUID cap past 14 duplicates, deleting the excess
            // unrecorded. Batching with a snapshot rewrite between
            // batches records every duplicate before its deletion,
            // however many there are. Only when recorded failures
            // fill the record beside the pair can a remainder not
            // be recorded; those are left in place and named,
            // never deleted unrecorded.
            let recorded_pair = snap_final.created_plan_guids.clone();
            let publish_snapshot = |snap: &Snapshot| -> Result<(), String> {
                serde_json::to_string_pretty(snap)
                    .map_err(|e| e.to_string())
                    .and_then(|t| {
                        if t.len() > 1_000_000 {
                            return Err("Backup snapshot is implausibly large and was rejected."
                                .to_string());
                        }
                        parse_snapshot(&t).map(|_| t)
                    })
                    .and_then(|t| write_atomic(&backup_file, &t))
            };
            let mut deleted = 0usize;
            let mut failed_deletes: Vec<String> = Vec::new();
            // Defensive identity filter: a candidate naming a
            // surviving pair plan, or a repeat of an earlier
            // candidate, is never a deletion target.
            let mut pending_deletes: Vec<String> = Vec::new();
            for guid in &dedup.delete {
                if !recorded_pair.iter().any(|kept| same_guid(kept, guid))
                    && !pending_deletes.iter().any(|seen| same_guid(seen, guid))
                {
                    pending_deletes.push(guid.clone());
                }
            }
            let mut initial_publish_error: Option<String> = if list_unreadable {
                Some("power plan list unreadable".to_string())
            } else {
                None
            };
            let mut published_once = false;
            if initial_publish_error.is_none() {
                loop {
                    let batch_len = pre_cleanup_batch_len(
                        recorded_pair.len(),
                        failed_deletes.len(),
                        pending_deletes.len(),
                    );
                    if batch_len == 0 && published_once {
                        if !pending_deletes.is_empty() {
                            // Recorded failures fill the 16-GUID
                            // record beside the pair: the remainder
                            // cannot be recorded, so it is not
                            // deleted. Name every one for manual
                            // removal instead of orphaning it
                            // silently.
                            cleanup_failed = true;
                            notes.push(format!(
                                "{} duplicate plan(s) could not be recorded beside the undeleted duplicates within the backup's 16-plan limit and were left in place, not deleted unrecorded: {}; delete them in Windows power settings",
                                pending_deletes.len(),
                                pending_deletes.join(", ")
                            ));
                            pending_deletes.clear();
                        }
                        break;
                    }
                    let batch: Vec<String> = pending_deletes.drain(..batch_len).collect();
                    let candidates: Vec<String> =
                        failed_deletes.iter().chain(batch.iter()).cloned().collect();
                    let (recorded, overflow) =
                        pre_cleanup_recorded_guids(&recorded_pair, &candidates);
                    if overflow > 0 {
                        // Unreachable by the batch sizing above;
                        // fail closed rather than delete a plan
                        // the record could not hold.
                        cleanup_failed = true;
                        let mut remainder = batch;
                        remainder.append(&mut pending_deletes);
                        notes.push(format!(
                            "{} duplicate plan(s) could not be recorded within the backup's 16-plan limit and were left in place, not deleted unrecorded: {}; delete them in Windows power settings",
                            remainder.len(),
                            remainder.join(", ")
                        ));
                        break;
                    }
                    snap_final.created_plan_guids = recorded;
                    if let Err(e) = publish_snapshot(&snap_final) {
                        if published_once {
                            // Earlier batches are recorded and
                            // deleted; this batch and the rest stay
                            // undeleted and are named. The companion
                            // is already recorded, so it stays.
                            cleanup_failed = true;
                            let mut remainder = batch;
                            remainder.append(&mut pending_deletes);
                            notes.push(format!(
                                "the backup could not be rewritten before the next duplicate batch ({e}), so {} duplicate plan(s) were left in place, not deleted unrecorded: {}",
                                remainder.len(),
                                remainder.join(", ")
                            ));
                        } else {
                            initial_publish_error = Some(e);
                        }
                        break;
                    }
                    published_once = true;
                    for guid_text in &batch {
                        let Some(duplicate) = Guid::parse_checked(guid_text) else {
                            cleanup_failed = true;
                            failed_deletes.push(guid_text.clone());
                            notes.push(format!(
                                "duplicate plan {guid_text} GUID does not parse and was left in place"
                            ));
                            continue;
                        };
                        // Never delete the active plan: the fresh plan
                        // is active, so this only fires if something
                        // switched plans mid-apply. An unreadable
                        // active plan also keeps the duplicate (and
                        // its record, via failed_deletes) for retry.
                        let active = active_scheme().map(|g| g.to_string());
                        if !plan_delete_allowed(active.as_deref(), guid_text) {
                            cleanup_failed = true;
                            failed_deletes.push(guid_text.clone());
                            notes.push(format!(
                                "duplicate plan {guid_text} was left in place because the active plan could not be proven different"
                            ));
                            continue;
                        }
                        if delete_scheme_verified(&duplicate) {
                            deleted += 1;
                        } else {
                            cleanup_failed = true;
                            failed_deletes.push(guid_text.clone());
                            notes.push(format!(
                                "duplicate plan {guid_text} could not be deleted or is still listed"
                            ));
                        }
                    }
                    if pending_deletes.is_empty() {
                        break;
                    }
                }
            }
            if published_once {
                if deleted > 0 {
                    notes.push(format!("{deleted} duplicate plan(s) removed"));
                }
                // A duplicate that could not be deleted stays
                // recorded as created, so rollback (or a later
                // apply) retries it instead of orphaning it as an
                // unrecorded same-named plan nothing touches.
                if deleted > 0 || !failed_deletes.is_empty() {
                    // Drop proven-deleted GUIDs from the record;
                    // undeleted duplicates stay recorded. The batch
                    // sizing keeps pair + failures within the cap,
                    // so nothing recorded is truncated here.
                    let (created, overflow) =
                        merge_failed_plan_deletes(&recorded_pair, &failed_deletes);
                    snap_final.created_plan_guids = created;
                    match publish_snapshot(&snap_final) {
                        Ok(()) => {
                            if !failed_deletes.is_empty() {
                                notes.push(
                                    "undeleted duplicate(s) stay recorded in the backup for rollback to retry"
                                        .into(),
                                );
                            }
                        }
                        Err(e) => notes.push(format!(
                            "the backup could not be rewritten after duplicate cleanup ({e}); recorded plans that were deleted are checked for existence on rollback"
                        )),
                    }
                    if overflow > 0 {
                        cleanup_failed = true;
                        notes.push(format!(
                            "{overflow} undeleted duplicate(s) exceed the backup's recorded-plan limit and are not tracked; delete them in Windows power settings"
                        ));
                    }
                }
                // Keep the surviving other-mode plan current. A
                // keeper that is the rollback target keeps its
                // values exactly as found.
                if !companion_created {
                    if let Some(keeper) = other_keeper {
                        if keeper.to_string().eq_ignore_ascii_case(&final_prev_guid) {
                            notes.push(format!(
                                "{} kept as the rollback target, values untouched",
                                other.plan_name()
                            ));
                        } else {
                            let (written, failed) =
                                write_mode_values(&keeper, other, cfg, hw.machine_kind());
                            notes.push(format!(
                                "{} values updated in place ({written} written{})",
                                other.plan_name(),
                                if failed > 0 {
                                    format!(", {failed} could not be written")
                                } else {
                                    String::new()
                                }
                            ));
                            if failed > 0 {
                                cleanup_failed = true;
                            }
                        }
                    }
                }
                if dedup.rollback_target.is_some() {
                    notes.push(format!(
                        "the previous plan was a duplicate, so rollback now returns to '{final_prev_name}'"
                    ));
                }
            } else if let Some(e) = initial_publish_error {
                // No valid snapshot, no deletions: the mode is
                // applied and the earlier backup still rolls back,
                // but duplicates stay until a later apply. A
                // companion created above is recorded nowhere
                // in that earlier backup, so remove it rather
                // than orphan an unrecorded mode-named plan
                // every later apply must leave untouched.
                cleanup_failed = true;
                notes.push(format!(
                    "backup could not be rewritten ({e}), so duplicate plans were left in place"
                ));
                if companion_created {
                    if let Some(keeper) = other_keeper {
                        let active = active_scheme().map(|g| g.to_string());
                        if plan_delete_allowed(active.as_deref(), &keeper.to_string())
                            && delete_scheme_verified(&keeper)
                        {
                            notes.push(format!(
                                "the new {} plan was removed again because it could not be recorded",
                                other.plan_name()
                            ));
                        } else {
                            notes.push(format!(
                                "the new {} plan ({keeper}) could not be removed or recorded; delete it in Windows power settings",
                                other.plan_name()
                            ));
                        }
                    }
                }
            }
            // Explained excess is not a cleanup failure: these
            // plans are left alone on purpose and the count check
            // below already accounts for their share. They are
            // named in the notes (and the manual guidance), but
            // the recorded pair being exact stays a success.
            if !dedup.protected_mode_named.is_empty() {
                notes.push("a built-in Windows plan carries a mode name and was left alone".into());
            }
            if !unrecorded_mode_named.is_empty() {
                let names: Vec<String> = unrecorded_mode_named
                    .iter()
                    .map(|(guid, name)| format!("'{name}' ({guid})"))
                    .collect();
                notes.push(format!(
                    "{} not recorded as created by AetherMode, so left untouched",
                    names.join(", ")
                ));
            }
            let after = list_schemes_checked();
            let count_named = |name: String| {
                after
                    .as_ref()
                    .map(|schemes| schemes.iter().filter(|(_, n)| *n == name).count())
            };
            let maximum_count = count_named(Mode::Maximum.plan_name());
            let efficient_count = count_named(Mode::Efficient.plan_name());
            // Same-named plans left alone on purpose (unrecorded
            // user plans, protected built-ins) explain their share
            // of the count: the recorded pair being exact is not a
            // cleanup failure just because they also exist.
            let explained = |name: String| {
                let unrecorded = unrecorded_mode_named
                    .iter()
                    .filter(|(_, n)| *n == name)
                    .count();
                let protected = after.as_ref().map_or(0, |schemes| {
                    schemes
                        .iter()
                        .filter(|(g, n)| {
                            *n == name
                                && dedup
                                    .protected_mode_named
                                    .iter()
                                    .any(|p| p.eq_ignore_ascii_case(&g.to_string()))
                        })
                        .count()
                });
                unrecorded + protected
            };
            let exactly_two = mode_plan_count_ok(
                maximum_count,
                efficient_count,
                explained(Mode::Maximum.plan_name()),
                explained(Mode::Efficient.plan_name()),
            );
            if !exactly_two {
                cleanup_failed = true;
            }
            let headline = if exactly_two {
                format!(
                    "exactly one recorded {} and one recorded {}",
                    Mode::Maximum.plan_name(),
                    Mode::Efficient.plan_name()
                )
            } else if let (Some(maximum_count), Some(efficient_count)) =
                (maximum_count, efficient_count)
            {
                format!(
                    "{} x{maximum_count} and {} x{efficient_count} remain",
                    Mode::Maximum.plan_name(),
                    Mode::Efficient.plan_name()
                )
            } else {
                "mode plan count could not be verified".to_string()
            };
            notes.insert(0, headline);
            step(
                &mut report,
                "Mode plans",
                !cleanup_failed,
                format!("{}.", notes.join("; ")),
            );
            if !unrecorded_mode_named.is_empty() {
                report.manual.push(
                    "A plan carrying a mode name is not recorded as created by AetherMode, so it was left untouched. If it is yours, rename it in Windows power settings; if an older copy left it, delete it there. Exactly two recorded mode plans are kept either way.".into(),
                );
            } else if maximum_count.is_some_and(|c| c > 1) || efficient_count.is_some_and(|c| c > 1)
            {
                report.manual.push(
                    "Extra AetherMode plans remain: delete the duplicates in Windows power settings, or apply a mode again.".into(),
                );
            }
            progress("Mode plans cleaned".into(), 0.50);
        }

        // 5. Mirror processor settings into the matching Windows 11 overlay
        //    scheme, best-effort: the overlay can otherwise override the
        //    plan's CPU values. Failure here never fails the apply, but what
        //    actually landed is read back and reported honestly.
        {
            let overlay = Guid::parse(match mode {
                Mode::Maximum => POWER_MODE_BEST_PERFORMANCE,
                Mode::Efficient => POWER_MODE_BEST_EFFICIENCY,
            });
            let mut mirrored = 0;
            let mut mirror_failed = 0;
            let mut clamped = 0;
            let mut mismatched = 0;
            for s in settings.iter().filter(|s| s.subgroup == SUB_PROCESSOR_GUID) {
                if (s.class1 || s.class2) && read_power(&overlay, s).is_none() {
                    continue;
                }
                match write_power(&overlay, s) {
                    Ok(()) => {
                        mirrored += 1;
                        // Readback: the overlay is where Windows is known to
                        // clamp the processor maximum to 100 in Efficient.
                        match read_power(&overlay, s) {
                            Some((ac, dc)) if ac == s.ac && dc == s.dc => {}
                            Some((ac, dc))
                                if mode == Mode::Efficient
                                    && s.name.starts_with("CPU max ")
                                    && ac == 100
                                    && dc == 100 =>
                            {
                                clamped += 1;
                            }
                            Some((ac, dc)) => {
                                mismatched += 1;
                                report.verify.push(format!(
                                    "Overlay {}: intended AC={} DC={}, actual AC={} DC={}",
                                    s.name, s.ac, s.dc, ac, dc
                                ));
                            }
                            None => {
                                if !optional_absent(s) {
                                    mismatched += 1;
                                }
                            }
                        }
                    }
                    Err(_) => {
                        if !(optional_absent(s) && read_power(&overlay, s).is_none()) {
                            mirror_failed += 1;
                        }
                    }
                }
            }
            report.overlay_mismatches = mismatched + mirror_failed;
            let overlay_ok = report.overlay_mismatches == 0;
            summary(
                &mut report,
                "Overlay mirror",
                overlay_ok,
                format!(
                "Processor settings mirrored into the {} overlay: {mirrored} written{}{}{}. Previous overlay values are in the backup snapshot.",
                if mode == Mode::Maximum { "Best Performance" } else { "Best Efficiency" },
                if clamped > 0 {
                    format!(", {clamped} held at 100 by Windows (known clamp, harmless)")
                } else {
                    String::new()
                },
                if mismatched > 0 {
                    format!(", {mismatched} did not read back as written")
                } else {
                    String::new()
                },
                if mirror_failed > 0 {
                    format!(", {mirror_failed} could not be written")
                } else {
                    String::new()
                }
                ),
            );
        }

        // 6. Windows Power Mode vote. Absent/failing vote is a note, not a
        //    failure: the plan itself is already active.
        match set_power_mode_vote(mode) {
            Ok(()) => step(
                &mut report,
                "Power Mode vote",
                true,
                format!(
                    "AC+DC vote = {}",
                    if mode == Mode::Maximum {
                        "Best Performance"
                    } else {
                        "Best Efficiency"
                    }
                ),
            ),
            Err(e) => step(
                &mut report,
                "Power Mode vote",
                true,
                format!("skipped: {e}"),
            ),
        }
        progress("Power Mode set".into(), 0.54);

        // 7. Registry layer. The summary step counts registry writes only,
        //    never failures from earlier layers.
        step(&mut report, "Microsoft Edge", true, edge_detail);
        for w in &gpu_warnings {
            step(&mut report, "GPU pin", true, w.clone());
        }
        // Per-user writes (GPU preferences, DirectX global) cannot
        // be proven to reach the signed-in user when that user is
        // unidentifiable: warn in the report, never silent success.
        if let Some(warning) = gpu_pref_hive_warning() {
            step(
                &mut report,
                "GPU preference hive",
                false,
                format!(
                    "GPU preferences and the DirectX global setting were written to {}, but {warning}.",
                    gpu_hives.join(", ")
                ),
            );
            report.manual.push(
                "Run AetherMode as the signed-in user (or check the signed-in session) so GPU preferences land in that user's hive."
                    .into(),
            );
        }
        let all_writes: Vec<&RegWrite> = reg_plan
            .iter()
            .chain(startup.iter())
            .chain(gpu.iter())
            .collect();
        let write_total = all_writes.len().max(1) as f32;
        let mut reg_failures = 0;
        for (i, w) in all_writes.iter().enumerate() {
            // Per-app GPU preferences merge with sibling tokens and
            // land in every target hive (signed-in user included
            // when elevated as a different admin), exactly like the
            // immediate write from Settings. A plain HKCU overwrite
            // here used to erase Auto HDR / flip-model tokens and
            // strand the preference in the wrong user's hive.
            let rc = if w.key.eq_ignore_ascii_case(GPU_PREF_KEY) && w.value != DIRECTX_GLOBAL_VALUE
            {
                match w.val.as_ref().and_then(|v| match v {
                    RegVal::Str(s) => parse_gpu_pref_value(s),
                    _ => None,
                }) {
                    Some(pref) => {
                        crate::platform::record_gpu_pref_original(&w.value).and_then(|()| {
                            crate::platform::write_gpu_pref_one_hive(&w.hive, &w.value, pref)
                        })
                    }
                    None => match &w.val {
                        Some(v) => reg_write(&w.hive, &w.key, &w.value, v)
                            .map_err(|e| registry_error_text(e, w)),
                        None => reg_delete_value(&w.hive, &w.key, &w.value)
                            .map_err(|e| registry_error_text(e, w)),
                    },
                }
            } else {
                match &w.val {
                    Some(v) => reg_write(&w.hive, &w.key, &w.value, v)
                        .map_err(|e| registry_error_text(e, w)),
                    None => reg_delete_value(&w.hive, &w.key, &w.value)
                        .map_err(|e| registry_error_text(e, w)),
                }
            };
            if let Err(e) = rc {
                reg_failures += 1;
                step(&mut report, &w.label, false, e);
            }
            if i % 8 == 0 || i + 1 == all_writes.len() {
                progress(
                    format!("Windows settings ({}/{})", i + 1, all_writes.len()),
                    0.54 + 0.18 * (i as f32 + 1.0) / write_total,
                );
            }
        }
        summary(&mut report, "Registry layer", reg_failures == 0, format!(
            "{} registry writes attempted (background apps, throttling, Game Mode/DVR/HAGS, browsers, startup, GPU preferences), {} failed.{}",
            all_writes.len(), reg_failures,
            if reg_failures > 0 { " Failures named above." } else { "" }
        ));
        // Registry readback for the base writes. Skipped: GpuPreference=0
        // (Windows does not persist it) and StartupApproved blobs.
        {
            let owned: Vec<RegWrite> = all_writes.iter().map(|w| (*w).clone()).collect();
            let mismatches =
                registry_drift(&owned, &|hive, key, value| reg_read_ex(hive, key, value));
            // Every write is read back now, StartupApproved and
            // GpuPreference=0 included, so the count is the whole set.
            let checked = all_writes.len();
            report.registry_mismatches = mismatches.len();
            for m in &mismatches {
                report.verify.push(format!(
                    "Registry {}: readback does not match the written value",
                    m.trim_start_matches("Drift: ")
                ));
            }
            summary(
                &mut report,
                "Registry readback",
                mismatches.is_empty(),
                format!(
                    "{checked} values read back{}",
                    if mismatches.is_empty() {
                        ", all match.".to_string()
                    } else {
                        format!(
                            ", {} mismatched: {}",
                            mismatches.len(),
                            mismatches.join(", ")
                        )
                    }
                ),
            );
        }
        progress("Windows settings applied".into(), 0.74);

        // 8. Vendor guidance + display. Standalone: this app calls no
        //    other app, so the vendor profile/fan step is always honest
        //    manual guidance. Refresh and brightness use own Windows
        //    display APIs only.
        let brand = hw.brand();
        let target_hz = choose_refresh(mode, cfg, &hw.display_rates_hz);
        let brightness = live_brightness(mode, cfg, hw.on_ac);
        let (brightness_ac, brightness_dc) = brightness_pair(mode, cfg);
        let kind = hw.machine_kind();
        if !cfg.show_vendor_guidance {
            step(
                &mut report,
                "Vendor profile",
                true,
                "Guidance turned off in Settings. Nothing was written; this app uses no external tool.".into(),
            );
        } else if kind == ChassisKind::Desktop {
            step(
                &mut report,
                "Vendor profile",
                true,
                "Desktop: no laptop vendor profile to set. Fan curves stay on their automatic curve; nothing was written.".into(),
            );
            report.manual.push(Brand::desktop_guidance(mode));
        } else {
            step(
                &mut report,
                "Vendor profile (manual)",
                true,
                format!(
                    "{} profile and fans are a manual step: this app is standalone and calls no other app. Exact steps below; fan boost must stay OFF.",
                    brand.label()
                ),
            );
            report.manual.push(brand.manual_guidance(mode));
            report.manual.push(brand.manual_notice().into());
        }
        progress("Vendor guidance done".into(), 0.78);
        // Brightness: plan value already written; also set the live panel
        // level on portables through the display driver. A rejection is a
        // named warning, not a fake success and not a failed mode.
        if kind.is_portable() {
            match set_panel_brightness(brightness_ac, brightness_dc) {
                Ok(()) => step(
                    &mut report,
                    "Panel brightness",
                    true,
                    format!("{brightness_ac}% plugged in / {brightness_dc}% on battery set on the internal panel through the Windows display driver."),
                ),
                Err(e) => step(
                    &mut report,
                    "Panel brightness",
                    true,
                    format!("Plan brightness is {brightness}%; live panel set was not accepted ({e}). Windows applies the plan value on the next power-source change or restart."),
                ),
            }
        }
        // Display refresh via native API, then read the actual rate back.
        // Only the primary (internal) panel is ever changed.
        match target_hz {
            None => step(
                &mut report,
                "Display refresh",
                true,
                "Display rates were not read, so the refresh rate was left unchanged. Only the primary display is ever changed.".into(),
            ),
            Some(hz) => {
                let fallback_note = if mode == Mode::Efficient
                    && cfg.efficient_refresh_hz > 0
                    && hz != cfg.efficient_refresh_hz
                {
                    format!(
                        " ({} Hz not offered by this display, using {hz} Hz)",
                        cfg.efficient_refresh_hz
                    )
                } else {
                    String::new()
                };
                match set_refresh(hz) {
                    Ok(()) => {
                        let (actual, ..) = display_info();
                        step(
                            &mut report,
                            "Display refresh",
                            actual == hz,
                            if actual == hz {
                                format!("{hz} Hz applied on the primary display and read back{fallback_note}")
                            } else {
                                format!("Set {hz} Hz but the display reports {actual} Hz{fallback_note}")
                            },
                        );
                    }
                    Err(e) => step(
                        &mut report,
                        "Display refresh",
                        false,
                        format!("{e}{fallback_note}"),
                    ),
                }
            }
        }
        progress("Display done".into(), 0.86);

        // 9. Verify readback of every power value. All rewrites happen
        //    first, then ONE re-activation, then a final re-read.
        let mut to_correct: Vec<&PowerSetting> = Vec::new();
        let mut checked = 0usize;
        let mut ok_count = 0usize;
        for s in &settings {
            match read_power(&plan, s) {
                Some((ac, dc)) => {
                    checked += 1;
                    if ac != s.ac || dc != s.dc {
                        to_correct.push(s);
                    } else {
                        ok_count += 1;
                        report
                            .verify
                            .push(format!("{}: AC={} DC={} OK", s.name, ac, dc));
                        report.manual.push(format!("{}: {}", s.name, s.why));
                    }
                }
                None => {
                    if optional_absent(s) {
                        report
                            .verify
                            .push(format!("{}: absent on this system, skipped", s.name));
                    } else {
                        checked += 1;
                        to_correct.push(s);
                        report
                            .verify
                            .push(format!("{}: MISSING on this system, rewriting", s.name));
                    }
                }
            }
        }
        let mut mismatches = Vec::new();
        if !to_correct.is_empty() {
            for s in &to_correct {
                let _ = write_power(&plan, s);
            }
            let rc = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &plan) };
            if rc != 0 {
                report.verify.push(format!(
                    "Re-activation after self-correct failed (error {rc})"
                ));
                step(
                    &mut report,
                    "Re-activate plan",
                    false,
                    format!("PowerSetActiveScheme error {rc} after self-correct."),
                );
            }
            for s in &to_correct {
                match read_power(&plan, s) {
                    Some((ac, dc)) if ac == s.ac && dc == s.dc => {
                        ok_count += 1;
                        report.verify.push(format!(
                            "{}: intended AC={} DC={}, corrected to AC={} DC={}",
                            s.name, s.ac, s.dc, ac, dc
                        ));
                    }
                    Some((ac, dc)) => {
                        mismatches.push(s.name.to_string());
                        report.verify.push(format!(
                            "{}: intended AC={} DC={}, actual AC={} DC={}",
                            s.name, s.ac, s.dc, ac, dc
                        ));
                    }
                    None => {
                        // Everything in to_correct was checked (or
                        // missing and rewritten): unreadable now is
                        // a mismatch even for an optional row that
                        // was present at the first read. Optional
                        // rows absent at the first read never enter
                        // to_correct, so this cannot false-fail them.
                        mismatches.push(s.name.to_string());
                        report
                            .verify
                            .push(format!("{}: unreadable after write", s.name));
                    }
                }
            }
        }
        report.verify_checked = checked;
        report.verify_ok = ok_count;
        if mismatches.is_empty() {
            summary(
                &mut report,
                "Verify",
                true,
                format!(
                    "{ok_count} of {checked} power values read back correct{}",
                    if checked < settings.len() {
                        format!(
                            "; {} core-class copies absent on this system, skipped",
                            settings.len() - checked
                        )
                    } else {
                        String::new()
                    }
                ),
            );
        } else {
            summary(
                &mut report,
                "Verify",
                false,
                format!("Mismatch after self-correct: {}", mismatches.join(", ")),
            );
        }
        // Stored values matching is not proof the mode is live: a
        // vendor tool or the user can switch plans mid-apply. The
        // final active-plan check is a leaf step, so a mismatch can
        // never headline as applied and verified.
        if active_scheme() == Some(plan) {
            step(
                &mut report,
                "Plan still active",
                true,
                format!("{} is the active plan", mode.plan_name()),
            );
        } else {
            step(
                &mut report,
                "Plan still active",
                false,
                "another plan became active during apply; this mode is not live".into(),
            );
        }
        progress("Verified".into(), 1.0);

        report
            .manual
            .push("Restart Windows once after switching modes. Some values need it.".into());
        report.manual.push("Restart browsers for tab-policy changes. Tab sleeping inside a browser is set in that browser's own settings.".into());
        report.manual.push("Vendor tuning tools: dynamic boost and any automatic profile switching must stay OFF, or they will fight this mode.".into());
        if mode == Mode::Efficient && kind.is_portable() {
            report.manual.push("Unplug external monitors on battery: a monitor wired to the discrete GPU keeps it awake.".into());
            report.manual.push("Wait 60 s after closing apps, then judge battery drain. If the drain stays high, an app is waking the discrete GPU.".into());
            report.manual.push("GPU overlay and RGB lighting keep the discrete GPU awake: turn the overlay off in Efficient.".into());
        } else if mode == Mode::Efficient {
            report.manual.push("Efficient on a desktop means quiet and cool: the CPU boost ceiling is lowered and fans stay on their automatic curve.".into());
        } else {
            report.manual.push(
                "Fans must follow temperature only, on their automatic curve, never fan boost."
                    .into(),
            );
        }
        report.finished_at = now_string();
        report
    }

    /// Adapters attached to the desktop (driving a display), from
    /// EnumDisplayDevices. This enumerates display devices only; it does
    /// not query the discrete GPU driver, so it cannot wake a sleeping
    /// hybrid GPU. Mirroring drivers are excluded.
    fn display_adapters() -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        unsafe {
            for i in 0..64u32 {
                let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
                dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
                if EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) == 0 {
                    break;
                }
                let attached = dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0;
                let mirroring = dd.StateFlags & DISPLAY_DEVICE_MIRRORING_DRIVER != 0;
                if !attached || mirroring {
                    continue;
                }
                let name = String::from_utf16_lossy(&dd.DeviceString)
                    .trim_end_matches('\0')
                    .trim()
                    .to_string();
                if !name.is_empty() {
                    out.push(name);
                }
            }
        }
        out
    }

    fn filetime_u64(ft: &windows_sys::Win32::Foundation::FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
    }

    fn system_times() -> Option<(u64, u64, u64)> {
        unsafe {
            let mut idle: windows_sys::Win32::Foundation::FILETIME = std::mem::zeroed();
            let mut kernel: windows_sys::Win32::Foundation::FILETIME = std::mem::zeroed();
            let mut user: windows_sys::Win32::Foundation::FILETIME = std::mem::zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
                return None;
            }
            Some((
                filetime_u64(&idle),
                filetime_u64(&kernel),
                filetime_u64(&user),
            ))
        }
    }

    /// Total CPU load from GetSystemTimes deltas. The previous snapshot is
    /// kept between polls (500 ms apart while the dashboard is visible); the
    /// first read, or one after a long gap, takes two snapshots 300 ms
    /// apart on this worker thread so the gauge is real immediately.
    fn cpu_load_percent() -> Option<f32> {
        use std::sync::{Mutex, OnceLock};
        type PrevTimes = Mutex<Option<(std::time::Instant, (u64, u64, u64))>>;
        static PREV: OnceLock<PrevTimes> = OnceLock::new();
        let cell = PREV.get_or_init(|| Mutex::new(None));
        let now = system_times()?;
        let mut guard = match cell.lock() {
            Ok(g) => g,
            Err(_) => return None,
        };
        let fresh = match *guard {
            Some((at, prev)) if at.elapsed() <= std::time::Duration::from_secs(15) => {
                cpu_load_from_times(prev, now)
            }
            _ => None,
        };
        if let Some(load) = fresh {
            *guard = Some((std::time::Instant::now(), now));
            return Some(load);
        }
        // No usable previous snapshot: measure a short interval now.
        drop(guard);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let later = system_times()?;
        if let Ok(mut guard) = cell.lock() {
            *guard = Some((std::time::Instant::now(), later));
        }
        cpu_load_from_times(now, later)
    }

    /// RAM used percent and GiB from GlobalMemoryStatusEx.
    fn ram_reading(s: &mut Sensors) {
        let mut mem: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 && mem.ullTotalPhys > 0 {
            let total = mem.ullTotalPhys as f64;
            let used = total - mem.ullAvailPhys.min(mem.ullTotalPhys) as f64;
            s.ram_used_percent = Some(((used / total) * 100.0).clamp(0.0, 100.0) as f32);
            s.ram_used_gb = Some((used / 1_073_741_824.0) as f32);
            s.ram_total_gb = Some((total / 1_073_741_824.0) as f32);
        }
    }

    /// LUIDs of adapters driving an active display, from
    /// QueryDisplayConfig: passive OS display state, opens no GPU
    /// device, cannot wake a sleeping discrete GPU.
    /// None when the query fails or names no adapter: the load
    /// split is then unknown, never guessed.
    fn display_adapter_luids() -> Option<Vec<(i32, u32)>> {
        use windows_sys::Win32::Devices::Display::*;
        unsafe {
            // Retry the sizing dance: a display change between
            // sizing and querying makes the first query fail
            // with insufficient buffer, which is not "unknown
            // forever" until the retry also fails.
            for _ in 0..3 {
                let mut paths: u32 = 0;
                let mut modes: u32 = 0;
                if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) != 0
                    || paths == 0
                    || paths > 64
                    || modes > 4096
                {
                    return None;
                }
                let mut path_buf: Vec<DISPLAYCONFIG_PATH_INFO> =
                    vec![std::mem::zeroed(); paths as usize];
                let mut mode_buf: Vec<DISPLAYCONFIG_MODE_INFO> =
                    vec![std::mem::zeroed(); (modes as usize).max(1)];
                let allocated_paths = paths as usize;
                if QueryDisplayConfig(
                    QDC_ONLY_ACTIVE_PATHS,
                    &mut paths,
                    path_buf.as_mut_ptr(),
                    &mut modes,
                    mode_buf.as_mut_ptr(),
                    std::ptr::null_mut(),
                ) != 0
                {
                    continue;
                }
                let mut out: Vec<(i32, u32)> = Vec::new();
                for path in path_buf.iter().take((paths as usize).min(allocated_paths)) {
                    let luid = (
                        path.sourceInfo.adapterId.HighPart,
                        path.sourceInfo.adapterId.LowPart,
                    );
                    // The zero LUID names no adapter.
                    if luid != (0, 0) && !out.contains(&luid) {
                        out.push(luid);
                    }
                }
                return (!out.is_empty()).then_some(out);
            }
            None
        }
    }

    /// Read one PDH formatted counter array, bounded at every
    /// step. Instances can appear between the sizing call and
    /// the fill call, so MORE_DATA retries with the new size
    /// (bounded) instead of reporting no data. The name scan
    /// is bounded by the allocation actually made, never by
    /// the size the OS reports back, and a name with no NUL
    /// inside the buffer (or pointing outside it) is skipped
    /// rather than truncated into a plausible instance. A
    /// count that cannot fit the buffer fails the whole read:
    /// partial instances claimed complete would mis-split the
    /// adapters. Passive counters only; no GPU device opens.
    fn pdh_counter_instances(
        counter: windows_sys::Win32::System::Performance::PDH_HCOUNTER,
    ) -> Option<Vec<(String, f64)>> {
        use windows_sys::Win32::System::Performance::*;
        unsafe {
            let mut size: u32 = 0;
            let mut count: u32 = 0;
            let rc = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                std::ptr::null_mut(),
            );
            if rc != PDH_MORE_DATA || size == 0 || count == 0 || size > 16 * 1024 * 1024 {
                return None;
            }
            for _ in 0..3 {
                // u64 backing keeps the item array 8-aligned.
                let mut buf = vec![0u64; (size as usize).div_ceil(8)];
                let allocated = buf.len() * 8;
                let mut fill_size = size;
                let mut fill_count = count;
                let rc = PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_DOUBLE,
                    &mut fill_size,
                    &mut fill_count,
                    buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W,
                );
                if rc == PDH_MORE_DATA {
                    if fill_size == 0 || fill_size > 16 * 1024 * 1024 {
                        return None;
                    }
                    size = fill_size;
                    count = fill_count;
                    continue;
                }
                if rc != 0
                    || fill_count == 0
                    || fill_count as usize
                        > allocated / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
                {
                    return None;
                }
                let items = std::slice::from_raw_parts(
                    buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
                    fill_count as usize,
                );
                let buf_start = buf.as_ptr() as usize;
                let buf_end = buf_start + allocated;
                let mut instances: Vec<(String, f64)> = Vec::new();
                for item in items {
                    let status = item.FmtValue.CStatus;
                    if (status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA)
                        || item.szName.is_null()
                    {
                        continue;
                    }
                    let name_start = item.szName as usize;
                    if name_start < buf_start
                        || name_start >= buf_end
                        || !name_start.is_multiple_of(2)
                    {
                        continue;
                    }
                    let max_len = ((buf_end - name_start) / 2).min(512);
                    let mut len = 0usize;
                    while len < max_len && *item.szName.add(len) != 0 {
                        len += 1;
                    }
                    if len == max_len {
                        // No terminator inside the bound: a
                        // truncated name could still parse a
                        // pid/LUID and claim the wrong adapter.
                        continue;
                    }
                    let name =
                        String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, len));
                    instances.push((name, item.FmtValue.Anonymous.doubleValue));
                }
                return Some(instances);
            }
            None
        }
    }

    /// GPU engine loads from the Windows GPU Engine performance counters
    /// (the same passive source Task Manager uses for both adapters).
    /// PDH reads dxgkrnl accounting; no device is opened and no vendor
    /// library is called, so a sleeping discrete GPU stays asleep and
    /// simply has no instances. Split by display LUID so integrated and
    /// discrete are counted separately on hybrid laptops.
    ///
    /// The PDH query is persistent: utilisation is a rate between two
    /// collections, so keeping one query open and collecting once per
    /// poll gives the rate over the poll interval with no sleep. The
    /// old code opened a fresh query and slept 500 ms inside every
    /// poll, which delayed every sample and made the dashboard lag.
    /// Reads are throttled to 1 s (a rate over a longer interval is
    /// steadier); between reads the last real value is returned.
    fn gpu_loads() -> GpuLoads {
        use std::sync::{Mutex, OnceLock};
        use windows_sys::Win32::System::Performance::*;
        // (query, counter, primed) as usize so the static is Send.
        type PdhState = Mutex<Option<(usize, usize, bool, Option<std::time::Instant>)>>;
        type GpuCache =
            Mutex<Option<(std::time::Instant, (Option<f32>, Option<f32>, Option<f32>))>>;
        static PDH: OnceLock<PdhState> = OnceLock::new();
        static CACHE: OnceLock<GpuCache> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some((at, value)) = *guard {
                if at.elapsed() < std::time::Duration::from_secs(1) {
                    return value;
                }
            }
        }
        let cell = PDH.get_or_init(|| Mutex::new(None));
        let mut guard = match cell.lock() {
            Ok(g) => g,
            Err(_) => return (None, None, None),
        };
        let (query, counter, primed, last_collect) = match *guard {
            Some(state) => state,
            None => unsafe {
                let mut query: PDH_HQUERY = std::ptr::null_mut();
                if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 || query.is_null() {
                    return (None, None, None);
                }
                let path = wide("\\GPU Engine(*)\\Utilization Percentage");
                let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
                if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0
                    || counter.is_null()
                {
                    PdhCloseQuery(query);
                    return (None, None, None);
                }
                let state = (query as usize, counter as usize, false, None);
                *guard = Some(state);
                state
            },
        };
        let query = query as PDH_HQUERY;
        let counter = counter as PDH_HCOUNTER;
        let value = unsafe {
            if PdhCollectQueryData(query) != 0 {
                // Broken query: drop it so the next poll reopens clean.
                PdhCloseQuery(query);
                *guard = None;
                return (None, None, None);
            }
            if !primed || last_collect.is_some_and(|at| pdh_gap_needs_reprime(at.elapsed())) {
                // First collection only primes the rate; the next poll
                // (1 s later) returns the first real value. No sleep.
                // Same after a long gap: that collection averaged the
                // whole idle interval, so it re-primes instead of
                // publishing a historical average as live load.
                *guard = Some((
                    query as usize,
                    counter as usize,
                    true,
                    Some(std::time::Instant::now()),
                ));
                (None, None, None)
            } else {
                *guard = Some((
                    query as usize,
                    counter as usize,
                    true,
                    Some(std::time::Instant::now()),
                ));
                match pdh_counter_instances(counter) {
                    Some(instances) => {
                        gpu_loads_from_instances(&instances, display_adapter_luids().as_deref())
                    }
                    None => (None, None, None),
                }
            }
        };
        drop(guard);
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((std::time::Instant::now(), value));
        }
        value
    }

    /// Battery rate, throttled: the battery driver IOCTL is the
    /// heaviest sensor read and the rate moves slowly, so it is read
    /// at most every 2 s and the last real value is returned between.
    fn battery_rate_cached() -> (Option<f32>, Option<f32>) {
        use std::sync::{Mutex, OnceLock};
        type Cache = Mutex<Option<(std::time::Instant, (Option<f32>, Option<f32>))>>;
        static CACHE: OnceLock<Cache> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some((at, value)) = *guard {
                if at.elapsed() < std::time::Duration::from_secs(2) {
                    return value;
                }
            }
        }
        let value = battery_rate_watts();
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((std::time::Instant::now(), value));
        }
        value
    }

    /// Live sensors: battery from the power status + battery driver, CPU
    /// load from system times, RAM from GlobalMemoryStatusEx, GPU loads
    /// from passive PDH counters split integrated/discrete. No
    /// nvidia-smi, no NVML, ever. A missing source leaves fields empty.
    pub fn power_source_now() -> Option<bool> {
        let mut sps: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut sps) } == 0 {
            return None;
        }
        match sps.ACLineStatus {
            1 => Some(true),
            0 => Some(false),
            _ => None,
        }
    }

    pub fn read_sensors(gpu_poll: bool) -> Sensors {
        let mut s = Sensors::default();
        let mut sps: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        if unsafe { GetSystemPowerStatus(&mut sps) } != 0 {
            s.battery_percent = battery_percent_from_raw(sps.BatteryLifePercent);
            s.on_ac = match sps.ACLineStatus {
                1 => Some(true),
                0 => Some(false),
                _ => None,
            };
        }
        match s.on_ac {
            Some(false) => s.discharge_watts = battery_rate_cached().0,
            Some(true) => s.charge_watts = battery_rate_cached().1,
            None => {}
        }
        s.cpu_load_percent = cpu_load_percent();
        ram_reading(&mut s);
        if gpu_poll {
            let (display, discrete, busiest) = gpu_loads();
            s.gpu_display_percent = display;
            s.gpu_other_percent = discrete;
            s.gpu_load_percent = busiest;
        }
        s
    }

    pub fn drift_check(mode: Mode, cfg: &Config) -> Vec<String> {
        let mut out = Vec::new();
        let active = match active_scheme() {
            Some(g) => g,
            None => return vec!["Active plan unreadable.".into()],
        };
        let name = scheme_name(&active);
        out.push(format!(
            "Active plan: {} ({})",
            if name.is_empty() { "(unnamed)" } else { &name },
            active
        ));
        // Renamed recorded plan: still this mode, check its values.
        // Same-named plan the snapshot never recorded: not ours.
        let (recorded, has_created, active_recorded) = recorded_plan_identity(&active);
        let is_target = drift_is_target(recorded, mode, &name, has_created, active_recorded);
        if !is_target {
            out.push(format!(
                "Drift: {} is not active. Press Apply {} to self-correct.",
                mode.plan_name(),
                mode.label()
            ));
            return out;
        }
        // One detection for the whole check.
        let hw = detect_with_config(cfg);
        let kind = hw.machine_kind();
        let power = power_drift(mode, cfg, kind, &|s| read_power(&active, s));
        let power_bad = power.iter().filter(|l| l.starts_with("Drift:")).count();
        out.extend(power);
        // The registry layer is part of the mode too: a browser policy or
        // Game DVR value changed by another tool is drift just like a plan
        // value. Only values that exist and can be read are compared.
        let (edge_major, _) = edge_info();
        let gpu_hives = gpu_pref_target_hives();
        let mut writes = expand_directx_global_writes(
            registry_plan(mode, cfg, edge_major, browser_presence(&hw.discovered_apps)),
            &gpu_hives,
        );
        let mut extra_bad = 0usize;
        if let Err(e) = resolve_directx_write(&mut writes) {
            extra_bad += 1;
            out.push(format!("Drift: {e}."));
        }
        writes.extend(startup_writes(mode, cfg, &|hive_name, run, app| {
            reg_read(hive_name, run, app).is_some()
        }));
        let (gpu, _) = gpu_pref_writes(mode, cfg, &hw);
        writes.extend(expand_gpu_pref_writes(gpu, &gpu_hives));
        let hive_warning = gpu_pref_hive_warning();
        if hive_warning.is_some() {
            extra_bad += 1;
        }
        if let Some(warning) = &hive_warning {
            out.push(format!(
                "Drift: GPU preferences were checked in {} only, but {warning}.",
                gpu_hives.join(", ")
            ));
        }
        let reg = registry_drift(&writes, &|hive, key, value| reg_read_ex(hive, key, value));
        // DirectX-resolve and hive-warning drift count too: without
        // them a check whose only drift was one of those produced
        // neither "No drift" nor "Drift found", so no outcome/toast.
        let reg_bad = reg.iter().filter(|l| l.starts_with("Drift:")).count() + extra_bad;
        out.extend(reg);
        if power_bad == 0 && reg_bad == 0 && hive_warning.is_none() {
            out.push(format!(
                "No drift: all readable {} power values and {} registry values match.",
                mode.label(),
                writes.len()
            ));
        } else if power_bad > 0 || reg_bad > 0 {
            out.push(format!(
                "Drift found: {power_bad} power value(s), {reg_bad} registry value(s). Press Apply {} to self-correct.",
                mode.label()
            ));
        }
        // Toggles off means unmanaged, not cleaned: say so instead of
        // reporting blind "No drift" over values left from before.
        if !cfg.apply_browser_policies {
            out.push(
                "Unmanaged: browser policies are off in Settings; any values already set remain."
                    .into(),
            );
        }
        if !cfg.apply_startup_apps {
            out.push(
                "Unmanaged: startup apps are off in Settings; any values already set remain."
                    .into(),
            );
        }
        if !cfg.apply_gpu_preferences {
            out.push(
                "Unmanaged: GPU preferences are off in Settings; any pins already set remain."
                    .into(),
            );
        }
        out.push(
            "Scope: active plan power values and the registry layer. Overlay, vendor profile and display rate are not drift-checked."
                .into(),
        );
        out
    }

    pub fn relaunch_elevated() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        unsafe {
            // The elevated copy starts while this window is still closing, so
            // it must be allowed past the single-instance mutex.
            let params = wide(ELEVATED_ARG);
            // Working directory is the exe folder, never the
            // caller's: the elevated copy must not resolve
            // anything relative to a folder the user happened
            // to launch from.
            let dir = exe
                .parent()
                .map(|d| wide(&d.display().to_string()))
                .unwrap_or_else(|| wide("."));
            let rc = ShellExecuteW(
                std::ptr::null_mut(),
                wide("runas").as_ptr(),
                wide(&exe.display().to_string()).as_ptr(),
                params.as_ptr(),
                dir.as_ptr(),
                SW_SHOWNORMAL,
            );
            if (rc as isize) > 32 {
                Ok(())
            } else {
                Err(format!("ShellExecute runas failed ({})", rc as isize))
            }
        }
    }

    pub fn shell_open(path: &str) -> Result<(), String> {
        // An embedded NUL would truncate the path at the OS
        // boundary and open a different file than named.
        if path.is_empty() || path.contains('\0') {
            return Err(format!("Could not open {path}"));
        }
        unsafe {
            let rc = ShellExecuteW(
                std::ptr::null_mut(),
                wide("open").as_ptr(),
                wide(path).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
            if (rc as isize) > 32 {
                Ok(())
            } else {
                Err(format!("Could not open {path} ({})", rc as isize))
            }
        }
    }

    /// Standard Windows open-file dialog for adding an app exe.
    /// Returns None when the user cancels. The dialog is the system
    /// one (same as Settings > Graphics > Add desktop app), so it
    /// behaves exactly as Windows users expect.
    pub fn pick_exe_file() -> Option<PathBuf> {
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        let filter: Vec<u16> = "Programs (*.exe)\0*.exe\0All files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = wide("Add app");
        let mut file = vec![0u16; 32768];
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: filter.as_ptr(),
            nFilterIndex: 1,
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            lpstrTitle: title.as_ptr(),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
            ..Default::default()
        };
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok == 0 {
            return None;
        }
        // No terminator means the dialog filled the buffer:
        // a truncated path is not the file the user picked.
        let end = file.iter().position(|c| *c == 0)?;
        if end == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&file[..end])))
    }

    /// The exe's own icon as RGBA pixels, extracted the standard way
    /// (ExtractIconEx + GetIconInfo + GetDIBits). None when the exe
    /// has no icon or cannot be read; the UI then shows a plain
    /// placeholder, never a fake icon.
    pub fn exe_icon_rgba(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            let wide_path = wide(&path.display().to_string());
            let mut large: HICON = std::ptr::null_mut();
            let mut small: HICON = std::ptr::null_mut();
            let count = ExtractIconExW(wide_path.as_ptr(), 0, &mut large, &mut small, 1);
            if count == 0 || (large.is_null() && small.is_null()) {
                return None;
            }
            let icon = if large.is_null() { small } else { large };
            let other = if large.is_null() { large } else { small };
            let result = icon_to_rgba(icon);
            if !icon.is_null() {
                DestroyIcon(icon);
            }
            if !other.is_null() {
                DestroyIcon(other);
            }
            result
        }
    }

    unsafe fn icon_to_rgba(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
        let mut info = ICONINFO::default();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let cleanup = |info: &ICONINFO| {
            if !info.hbmColor.is_null() {
                DeleteObject(info.hbmColor as HGDIOBJ);
            }
            if !info.hbmMask.is_null() {
                DeleteObject(info.hbmMask as HGDIOBJ);
            }
        };
        if info.hbmColor.is_null() {
            cleanup(&info);
            return None;
        }
        let mut bm = BITMAP::default();
        if GetObjectW(
            info.hbmColor as HGDIOBJ,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bm as *mut BITMAP as *mut core::ffi::c_void,
        ) == 0
        {
            cleanup(&info);
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        if w <= 0 || h <= 0 || w > 512 || h > 512 {
            cleanup(&info);
            return None;
        }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            cleanup(&info);
            return None;
        }
        let read_bits = |bitmap: HBITMAP, height: i32| -> Option<Vec<u8>> {
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            // Negative height: top-down rows, matching egui images.
            bmi.bmiHeader.biHeight = -height;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits = vec![0u8; (w * height * 4) as usize];
            let lines = GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                bits.as_mut_ptr() as *mut core::ffi::c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            // A partial scan leaves zero rows that would read
            // as transparent pixels, not as a failed read.
            if lines != height {
                None
            } else {
                Some(bits)
            }
        };
        let color = read_bits(info.hbmColor, h);
        // Old icons carry no alpha channel; the mask decides opacity.
        let mask = if info.hbmMask.is_null() {
            None
        } else {
            read_bits(info.hbmMask, h)
        };
        DeleteDC(dc);
        cleanup(&info);
        let mut bits = color?;
        // BGRA -> RGBA.
        for px in bits.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        if bits.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
            match mask {
                Some(mask) => {
                    for (px, m) in bits
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(mask.as_chunks::<4>().0)
                    {
                        // Mask white = transparent, black = opaque.
                        px[3] = if m[0] > 127 { 0 } else { 255 };
                    }
                }
                None => {
                    for px in bits.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
            }
        }
        Some((w as u32, h as u32, bits))
    }

    /// (pid, image path) for every process of this program, any
    /// version folder. Measured (300-process simulation):
    /// recomputing the target claim keys and opening every process
    /// cost ~519 us of pure matching per check; hoisting the keys
    /// and, for plain paths, prefiltering on the snapshot's exe
    /// name brings the matching to ~12 us and opens only
    /// same-named processes.
    /// The prefilter is exact only for a plain path: its single
    /// claim key is the full path, so a match needs the same file
    /// name. A Squirrel identity — launcher (Update.exe /
    /// Squirrel.exe) or a version-folder exe — also carries the
    /// bare root key, which matches differently named exes under
    /// the same root (Squirrel.exe itself, a renamed exe in
    /// another version folder), so those keep the full scan.
    fn app_pids_with_images(path: &Path) -> Vec<(u32, String)> {
        use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
        let mut out = Vec::new();
        let path_text = path.display().to_string();
        let mine = gpu_app_claim_keys(&path_text);
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let prefilter = gpu_app_prefilter_exact(&path_text);
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut ok = Process32FirstW(snap, &mut entry);
            while ok != 0 {
                let pid = entry.th32ProcessID;
                if pid != 0 && pid != std::process::id() {
                    let name_matches = if prefilter {
                        let end = entry
                            .szExeFile
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.szExeFile.len());
                        String::from_utf16_lossy(&entry.szExeFile[..end])
                            .eq_ignore_ascii_case(&file_name)
                    } else {
                        true
                    };
                    if name_matches {
                        if let Some(image) = process_image_path(pid) {
                            // Same program under any version folder:
                            // Discord running from app-<old> is still
                            // Discord when the entry points at app-<new>.
                            let theirs = gpu_app_claim_keys(&image);
                            if theirs.iter().any(|k| mine.contains(k))
                                && !image.to_ascii_lowercase().ends_with("\\update.exe")
                            {
                                out.push((pid, image));
                            }
                        }
                    }
                }
                ok = Process32NextW(snap, &mut entry);
            }
            CloseHandle(snap);
        }
        out
    }

    /// PIDs whose image path is exactly this exe (case-insensitive).
    fn app_pids(path: &Path) -> Vec<u32> {
        app_pids_with_images(path)
            .into_iter()
            .map(|(pid, _)| pid)
            .collect()
    }

    fn process_image_path(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            // Grow to the long-path limit: a fixed 1024 buffer
            // made a running app under a long path read as not
            // running, so restart launched a second copy.
            let mut capacity = 1024usize;
            let result = loop {
                let mut buf = vec![0u16; capacity];
                let mut len = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
                if ok != 0 {
                    break (len > 0 && (len as usize) <= buf.len())
                        .then(|| String::from_utf16_lossy(&buf[..len as usize]).to_string());
                }
                if capacity >= 32768 {
                    break None;
                }
                capacity = (capacity * 2).min(32768);
            };
            CloseHandle(handle);
            result
        }
    }

    pub fn app_running(path: &Path) -> bool {
        !app_pids(path).is_empty()
    }

    /// (pid, image path) for every process of this program, any
    /// version folder. Diagnostic proof of which exe really runs.
    pub fn app_processes(path: &Path) -> Vec<(u32, String)> {
        // The enumeration already read each matched image path;
        // reopening every matched process to read it again was
        // pure waste.
        app_pids_with_images(path)
    }

    /// Electron proof: resources\app.asar beside the exe (Discord
    /// and friends). Only then may a Chromium switch be passed.
    pub fn is_electron_app(path: &Path) -> bool {
        path.parent()
            .map(|dir| dir.join("resources").join("app.asar").is_file())
            .unwrap_or(false)
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn ConvertSidToStringSidW(sid: *mut core::ffi::c_void, out: *mut *mut u16) -> i32;
    }

    fn token_user_sid(token: HANDLE) -> Option<String> {
        unsafe {
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            if len == 0 || len > 4096 {
                return None;
            }
            let mut buf = vec![0u8; len as usize];
            if GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                len,
                &mut len,
            ) == 0
            {
                return None;
            }
            if (len as usize) < std::mem::size_of::<TOKEN_USER>() || len as usize > buf.len() {
                return None;
            }
            // Byte buffer: alignment not guaranteed.
            let user = std::ptr::read_unaligned(buf.as_ptr() as *const TOKEN_USER);
            // The SID pointer must lie inside the returned
            // buffer before it is handed back to the OS.
            let sid_ptr = user.User.Sid as usize;
            let base = buf.as_ptr() as usize;
            if sid_ptr < base || sid_ptr + 8 > base + len as usize {
                return None;
            }
            let mut text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 || text.is_null() {
                return None;
            }
            let mut n = 0usize;
            while n < 256 && *text.add(n) != 0 {
                n += 1;
            }
            if n == 256 {
                // No terminator in bound: a truncated SID could
                // name a different user's hive.
                LocalFree(text as HLOCAL);
                return None;
            }
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text as HLOCAL);
            is_plausible_sid(&sid).then_some(sid)
        }
    }

    /// SID of this process token's user (HKCU owner).
    pub fn current_user_sid() -> Option<String> {
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let sid = token_user_sid(token);
            CloseHandle(token);
            sid
        }
    }

    /// SID of the signed-in interactive user, from the shell
    /// (explorer) process. Differs from current_user_sid only when
    /// elevated as another admin — exactly when HKCU writes would
    /// land in the wrong hive.
    pub fn interactive_user_sid() -> Option<String> {
        unsafe {
            let shell = GetShellWindow();
            if shell.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(shell, &mut pid);
            if pid == 0 {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut token: HANDLE = std::ptr::null_mut();
            let ok = OpenProcessToken(process, TOKEN_QUERY, &mut token);
            CloseHandle(process);
            if ok == 0 {
                return None;
            }
            let sid = token_user_sid(token);
            CloseHandle(token);
            // A service account is never the signed-in user.
            sid.filter(|sid| is_interactive_user_sid(sid))
        }
    }

    /// One passive PDH collection of GPU Engine instances,
    /// primed then sampled. Diagnostic/card use only, cached by
    /// callers; reading counters never wakes a sleeping GPU.
    fn gpu_engine_instances() -> Vec<(String, f64)> {
        use windows_sys::Win32::System::Performance::*;
        unsafe {
            let mut query: PDH_HQUERY = std::ptr::null_mut();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 || query.is_null() {
                return Vec::new();
            }
            let path = wide("\\GPU Engine(*)\\Utilization Percentage");
            let mut counter: PDH_HCOUNTER = std::ptr::null_mut();
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0
                || counter.is_null()
            {
                PdhCloseQuery(query);
                return Vec::new();
            }
            let mut out = Vec::new();
            if PdhCollectQueryData(query) == 0 {
                std::thread::sleep(std::time::Duration::from_millis(300));
                if PdhCollectQueryData(query) == 0 {
                    out = pdh_counter_instances(counter).unwrap_or_default();
                }
            }
            PdhCloseQuery(query);
            out
        }
    }

    /// Adapter verdict for these PIDs right now. Roles come from
    /// detected hardware identity vs display attachment; unknown
    /// roles stay Unknown, never guessed.
    pub fn app_gpu_verdict_now(pids: &[u32]) -> AppGpuVerdict {
        if pids.is_empty() {
            return AppGpuVerdict::NotRunning;
        }
        let hw = detect_with_config(&Config::default());
        let real = real_gpus(&hw.gpus);
        let discrete = real.iter().find(|g| is_discrete_gpu(g));
        let integrated = real.iter().find(|g| is_integrated_gpu(g));
        let discrete_drives = match (discrete, integrated) {
            (Some(d), Some(i)) => match (
                gpu_drives_display(d, &hw.display_gpus),
                gpu_drives_display(i, &hw.display_gpus),
            ) {
                (true, false) => Some(true),
                (false, true) => Some(false),
                _ => None,
            },
            _ => None,
        };
        app_gpu_verdict(
            pids,
            &gpu_engine_instances(),
            display_adapter_luids().as_deref(),
            discrete_drives,
        )
    }

    #[link(name = "advapi32")]
    extern "system" {
        // CreateProcessAsUserW needs SeAssignPrimaryTokenPrivilege,
        // which a different-admin token does not hold (error 1314).
        // CreateProcessWithTokenW needs only SeImpersonatePrivilege,
        // which administrators hold, so de-elevation works when
        // elevated as another admin too.
        fn CreateProcessWithTokenW(
            token: HANDLE,
            logon_flags: u32,
            application_name: *const u16,
            command_line: *mut u16,
            creation_flags: u32,
            environment: *const core::ffi::c_void,
            current_directory: *const u16,
            startup_info: *const STARTUPINFOW,
            process_information: *mut PROCESS_INFORMATION,
        ) -> i32;
    }

    #[link(name = "userenv")]
    extern "system" {
        fn CreateEnvironmentBlock(
            env: *mut *mut core::ffi::c_void,
            token: HANDLE,
            inherit: i32,
        ) -> i32;
        fn DestroyEnvironmentBlock(env: *mut core::ffi::c_void) -> i32;
    }

    /// Launch de-elevated with the signed-in user's token (from
    /// the shell process). AetherMode runs elevated for mode
    /// apply; a child spawned normally inherits that admin token,
    /// and Chromium/Electron apps launched elevated can lose
    /// their GPU process / hardware acceleration entirely — one
    /// more silent "still nothing". The app must start exactly
    /// as double-clicking it would: same user, same token.
    fn launch_deelevated(path: &Path, switch: Option<&str>) -> Result<(), String> {
        unsafe {
            let shell = GetShellWindow();
            if shell.is_null() {
                return Err("no shell window".into());
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(shell, &mut pid);
            if pid == 0 {
                return Err("shell process unreadable".into());
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return Err("shell process unreadable".into());
            }
            let mut token: HANDLE = std::ptr::null_mut();
            let ok = OpenProcessToken(process, TOKEN_DUPLICATE | TOKEN_QUERY, &mut token);
            CloseHandle(process);
            if ok == 0 {
                return Err("shell token unreadable".into());
            }
            // De-elevation target must be the signed-in user,
            // never a service account: a shell somehow running
            // as SYSTEM would launch the app as SYSTEM.
            match token_user_sid(token) {
                Some(sid) if is_interactive_user_sid(&sid) => {}
                _ => {
                    CloseHandle(token);
                    return Err("shell user is not the signed-in user".into());
                }
            }
            let mut primary: HANDLE = std::ptr::null_mut();
            // SecurityImpersonation = 2, TokenPrimary = 1.
            let ok = DuplicateTokenEx(
                token,
                0x0200_0000, // MAXIMUM_ALLOWED
                std::ptr::null(),
                2,
                1,
                &mut primary,
            );
            CloseHandle(token);
            if ok == 0 || primary.is_null() {
                return Err("token duplicate failed".into());
            }
            let mut env: *mut core::ffi::c_void = std::ptr::null_mut();
            // Fail closed: without the user's environment block
            // the child would inherit this elevated process's
            // environment (admin profile paths), which is not
            // the double-click launch this promises.
            if CreateEnvironmentBlock(&mut env, primary, 0) == 0 || env.is_null() {
                CloseHandle(primary);
                return Err("user environment block unavailable".into());
            }
            let exe = path.display().to_string();
            if exe.contains('\0') || exe.contains('"') {
                DestroyEnvironmentBlock(env);
                CloseHandle(primary);
                return Err("program path cannot be quoted safely".into());
            }
            let mut cmdline = wide(&match switch {
                Some(sw) => format!("\"{exe}\" {sw}"),
                None => format!("\"{exe}\""),
            });
            let dir = path
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .map(|d| wide(&d.display().to_string()))
                .unwrap_or_else(|| wide("."));
            let mut startup: STARTUPINFOW = std::mem::zeroed();
            startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            let mut info: PROCESS_INFORMATION = std::mem::zeroed();
            const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
            const LOGON_WITH_PROFILE: u32 = 0x0000_0001;
            let ok = CreateProcessWithTokenW(
                primary,
                LOGON_WITH_PROFILE,
                std::ptr::null(),
                cmdline.as_mut_ptr(),
                CREATE_UNICODE_ENVIRONMENT,
                env,
                dir.as_ptr(),
                &startup,
                &mut info,
            );
            let error = if ok == 0 { GetLastError() } else { 0 };
            DestroyEnvironmentBlock(env);
            CloseHandle(primary);
            if ok == 0 {
                return Err(format!("CreateProcessWithToken error {error}"));
            }
            CloseHandle(info.hProcess);
            CloseHandle(info.hThread);
            Ok(())
        }
    }

    /// Launch the added app from its own folder, as double-clicking
    /// it would. The GPU preference is read by Windows at launch;
    /// a proven Chromium/Electron app also gets Chromium's own
    /// GPU switch for the chosen preference. Elevated launches
    /// de-elevate to the signed-in user first.
    pub fn launch_app(path: &Path, pref: Option<u32>) -> Result<(), String> {
        let resolved = resolve_gpu_app_path(&path.display().to_string());
        let path = Path::new(&resolved);
        if !is_exe_path(&resolved) {
            return Err(format!("{} is not a program (.exe).", path.display()));
        }
        if !path.is_file() {
            return Err(format!("{} was not found.", path.display()));
        }
        let switch = pref.and_then(|pref| {
            chromium_gpu_switch(
                path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                is_electron_app(path),
                pref,
            )
        });
        // Never launch elevated silently: an elevated Chromium
        // app can lose hardware acceleration entirely, which reads
        // as the GPU preference doing nothing. If de-elevation
        // fails, say so and launch nothing.
        if is_elevated() {
            return launch_deelevated(path, switch).map_err(|e| {
                format!(
                    "Could not launch {} as the signed-in user ({e}), so it was not launched elevated: an elevated launch can lose GPU acceleration. Launch it normally instead.",
                    path.display()
                )
            });
        }
        let mut cmd = std::process::Command::new(path);
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            cmd.current_dir(dir);
        }
        if let Some(sw) = switch {
            cmd.arg(sw);
        }
        cmd.spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not launch {}: {e}", path.display()))
    }

    /// Graceful restart: ask every top-level window of the app to
    /// close (WM_CLOSE, so save prompts still appear), wait for the
    /// process to exit, then launch it again so the GPU preference
    /// takes effect. Never force-kills: if the app is still running
    /// after the wait, it is left alone and the user is told.
    pub fn restart_app(path: &Path, pref: Option<u32>) -> Result<String, String> {
        let resolved = resolve_gpu_app_path(&path.display().to_string());
        let path = Path::new(&resolved);
        let pids = app_pids(path);
        if pids.is_empty() {
            launch_app(path, pref)?;
            return Ok("Launched. It starts on the chosen GPU.".into());
        }
        unsafe extern "system" fn close_window(hwnd: HWND, lparam: LPARAM) -> i32 {
            let pids = &*(lparam as *const Vec<u32>);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pids.contains(&pid) {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            1
        }
        unsafe {
            EnumWindows(Some(close_window), &pids as *const Vec<u32> as LPARAM);
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if app_pids(path).is_empty() {
                launch_app(path, pref)?;
                return Ok("Restarted. It now runs on the chosen GPU.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        Err(
            "The app is still running. Chat apps like Discord close to the tray instead of quitting: quit it from its tray icon (right-click, Quit), then launch it here. It only moves GPU on a real restart."
                .into(),
        )
    }

    /// Single instance via a named mutex. The handle is leaked on purpose:
    /// it must live for the whole process. A second instance gets an
    /// "already running" window instead of a silent exit. Relaunches
    /// (elevated, or the copy an update install spawns) pass a flag and
    /// wait for the old window to close and free the mutex.
    pub fn already_running() -> bool {
        let args: Vec<String> = std::env::args().skip(1).collect();
        // Elevated relaunch and the copy spawned by an update install
        // both start while the previous window is still closing: wait
        // for the mutex instead of turning the new copy away.
        let wait_launch = launch_waits_for_previous(&args, is_elevated());
        unsafe {
            let name = wide(&format!("Local\\{APP_NAME}-single-instance"));
            // The elevated copy starts while the old window is closing, so
            // it waits briefly for the mutex to free instead of either
            // running alongside the old copy or being turned away.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            loop {
                let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
                let decision = mutex_decision(
                    handle.is_null(),
                    GetLastError(),
                    wait_launch,
                    std::time::Instant::now() >= deadline,
                );
                match decision {
                    MutexDecision::Own => {
                        // The handle is intentionally never closed: it
                        // must stay open for the whole process.
                        return false;
                    }
                    MutexDecision::AlreadyRunning => {
                        if !handle.is_null() {
                            CloseHandle(handle);
                        }
                        return true;
                    }
                    MutexDecision::Retry => {
                        if !handle.is_null() {
                            CloseHandle(handle);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
        }
    }
    /// Round the window corners after creation. Flat design: no backdrop
    /// material, the window is opaque. Returns the hwnd.
    pub fn init_window(hwnd: isize) -> isize {
        use windows_sys::Win32::Graphics::Dwm::*;
        if hwnd == 0 {
            return 0;
        }
        unsafe {
            let pref: i32 = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &pref as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
        }
        hwnd
    }

    /// Match the native title bar to the app theme.
    pub fn system_apps_use_light_theme() -> Option<bool> {
        // HKCU ...\Themes\Personalize, AppsUseLightTheme: 1 = light
        // app mode, 0 = dark. Anything else (absent, wrong type, other
        // value) stays unknown instead of being guessed.
        match reg_read(
            "HKCU",
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
        ) {
            Some(RegVal::Dword(1)) => Some(true),
            Some(RegVal::Dword(0)) => Some(false),
            _ => None,
        }
    }

    /// Windows Animation effects (Settings > Accessibility > Visual
    /// effects), read through the documented accessibility parameter
    /// SPI_GETCLIENTAREAANIMATION: pvParam receives TRUE when
    /// animations are enabled, FALSE when the user turned them off.
    /// A failed read stays unknown instead of being guessed.
    pub fn system_animations_enabled() -> Option<bool> {
        let mut enabled: i32 = 0;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut enabled as *mut i32 as *mut core::ffi::c_void,
                0,
            )
        };
        if ok != 0 {
            Some(enabled != 0)
        } else {
            None
        }
    }

    pub fn set_titlebar_theme(hwnd: isize, dark: bool) {
        use windows_sys::Win32::Graphics::Dwm::*;
        if hwnd == 0 {
            return;
        }
        let v: i32 = if dark { 1 } else { 0 };
        unsafe {
            DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &v as *const i32 as *const _,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

#[cfg(windows)]
pub use win::{
    already_running, apply, current_mode, detect_with_config, drift_check, init_window,
    power_source_now, read_sensors, relaunch_elevated, rollback_last, set_titlebar_theme,
    system_animations_enabled, system_apps_use_light_theme,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("aethermode-atomic-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn leftovers(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn pdh_gap_reprime_threshold() {
        assert!(!pdh_gap_needs_reprime(std::time::Duration::from_secs(1)));
        assert!(!pdh_gap_needs_reprime(std::time::Duration::from_secs(5)));
        assert!(pdh_gap_needs_reprime(std::time::Duration::from_secs(6)));
        assert!(pdh_gap_needs_reprime(std::time::Duration::from_secs(3600)));
    }

    #[test]
    fn pre_cleanup_record_keeps_duplicates_until_deleted() {
        let pair = vec!["{AAAA}".to_string(), "{BBBB}".to_string()];
        let delete = vec!["{CCCC}".to_string(), "{aaaa}".to_string()];
        let (recorded, overflow) = pre_cleanup_recorded_guids(&pair, &delete);
        assert_eq!(overflow, 0);
        assert_eq!(recorded, vec!["{AAAA}", "{BBBB}", "{CCCC}"]);
    }

    #[test]
    fn invalid_utf8_state_heals_on_save_with_backup() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-state-utf8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        std::fs::write(&path, [0xff, 0xfe, 0x00, 0x01]).unwrap();
        save_state_to(&path, &AppState::default()).unwrap();
        let healed = std::fs::read_to_string(&path).unwrap();
        assert!(parse_state(&healed).is_some(), "{healed}");
        assert!(
            dir.join("state.json.bad").exists(),
            "invalid original must be preserved"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_synced_round_trips_contents() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-copy-synced-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("a.bin");
        let to = dir.join("b.bin");
        std::fs::write(&from, b"preserved").unwrap();
        assert_eq!(copy_synced(&from, &to).unwrap(), 9);
        assert_eq!(std::fs::read(&to).unwrap(), b"preserved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copy_synced_never_overwrites_or_follows_a_planted_link() {
        let dir = scratch("copy-synced-exclusive");
        let from = dir.join("a.bin");
        std::fs::write(&from, b"new bytes").unwrap();
        // Existing destination: refused, bytes untouched.
        let to = dir.join("b.bin");
        std::fs::write(&to, b"earlier copy").unwrap();
        assert!(copy_synced(&from, &to).is_err());
        assert_eq!(std::fs::read(&to).unwrap(), b"earlier copy");
        // Dangling symlink at the preservation name: taken, and
        // the unique-name picker skips it instead of copying
        // through it onto its target.
        #[cfg(unix)]
        {
            let victim = dir.join("victim.bin");
            let link = dir.join("state.json.bad");
            std::os::unix::fs::symlink(&victim, &link).unwrap();
            assert!(path_taken(&link));
            assert!(copy_synced(&from, &link).is_err());
            assert!(!victim.exists(), "copy must not land through the link");
            assert_eq!(
                unique_sibling_bad(&dir.join("state.json")),
                dir.join("state.json.bad2")
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preserve_broken_large_same_size_different_bytes_keeps_both() {
        let dir = scratch("preserve-broken-large");
        let path = dir.join("gpu-pref-originals.json");
        let mut first = vec![b'a'; 1_000_001];
        std::fs::write(&path, &first).unwrap();
        preserve_broken_file(&path);
        preserve_broken_file(&path);
        assert!(!dir.join("gpu-pref-originals.json.bad2").exists());
        // Same size, different bytes: not already preserved.
        first[500_000] = b'b';
        std::fs::write(&path, &first).unwrap();
        preserve_broken_file(&path);
        assert_eq!(
            std::fs::read(dir.join("gpu-pref-originals.json.bad")).unwrap()[500_000],
            b'a'
        );
        assert_eq!(
            std::fs::read(dir.join("gpu-pref-originals.json.bad2")).unwrap()[500_000],
            b'b'
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn push_guid_ci_dedups_case_variants() {
        let mut list = vec!["AAAAAAAA-1111-2222-3333-444444444444".to_string()];
        push_guid_ci(&mut list, "aaaaaaaa-1111-2222-3333-444444444444");
        assert_eq!(list.len(), 1);
        push_guid_ci(&mut list, "bbbbbbbb-1111-2222-3333-444444444444");
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn consume_backup_snapshot_first_pointer_second() {
        // Locked snapshot (a directory remove_file cannot take):
        // error, and the pointer must survive so the backup stays
        // reachable for the retry the message promises.
        let dir = scratch("consume-locked-snapshot");
        let snap = dir.join("backup-maximum.json");
        std::fs::create_dir_all(&snap).unwrap();
        let pointer = dir.join("last-backup.txt");
        std::fs::write(&pointer, "Maximum").unwrap();
        let err = consume_backup_snapshot(&snap, Some(&pointer)).unwrap_err();
        assert!(err.contains("snapshot could not be removed"), "{err}");
        assert!(pointer.exists(), "pointer must survive a kept backup");
        assert!(snap.exists());
        let _ = std::fs::remove_dir_all(&dir);

        // Both removable: fully consumed, no warning.
        let dir = scratch("consume-both");
        let snap = dir.join("backup-maximum.json");
        std::fs::write(&snap, "{}").unwrap();
        let pointer = dir.join("last-backup.txt");
        std::fs::write(&pointer, "Maximum").unwrap();
        assert_eq!(consume_backup_snapshot(&snap, Some(&pointer)), Ok(None));
        assert!(!snap.exists() && !pointer.exists());
        let _ = std::fs::remove_dir_all(&dir);

        // Snapshot gone but pointer stuck: consumed with a warning,
        // never reported as a kept backup.
        let dir = scratch("consume-stuck-pointer");
        let snap = dir.join("backup-maximum.json");
        std::fs::write(&snap, "{}").unwrap();
        let pointer = dir.join("last-backup.txt");
        std::fs::create_dir_all(&pointer).unwrap();
        let warning = consume_backup_snapshot(&snap, Some(&pointer))
            .unwrap()
            .expect("stuck pointer warns");
        assert!(warning.contains("backup is consumed"), "{warning}");
        assert!(!snap.exists(), "snapshot is consumed first");
        assert!(pointer.exists());
        let _ = std::fs::remove_dir_all(&dir);

        // Legacy snapshot with no pointer, and a snapshot already
        // gone with only its pointer left: both consume cleanly.
        let dir = scratch("consume-legacy");
        let snap = dir.join("last-backup.json");
        std::fs::write(&snap, "{}").unwrap();
        assert_eq!(consume_backup_snapshot(&snap, None), Ok(None));
        assert!(!snap.exists());
        let pointer = dir.join("last-backup.txt");
        std::fs::write(&pointer, "Maximum").unwrap();
        assert_eq!(consume_backup_snapshot(&snap, Some(&pointer)), Ok(None));
        assert!(!pointer.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_replaces_and_leaves_no_temp() {
        let dir = scratch("replace");
        let path = dir.join("state.json");
        write_atomic(&path, "first").unwrap();
        write_atomic(&path, "second, longer").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second, longer");
        assert_eq!(leftovers(&dir), ["state.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_concurrent_writers_never_mix() {
        // Overlapping copies share one destination; with one shared temp
        // name they truncated each other and could publish a mix. The
        // survivor must be exactly one whole payload, with no temps.
        let dir = scratch("concurrent");
        let path = dir.join("backup-maximum.json");
        let payloads: Vec<String> = (0..8)
            .map(|i| (b'a' + i) as char)
            .map(|c| c.to_string().repeat(4096))
            .collect();
        let handles: Vec<_> = payloads
            .iter()
            .map(|payload| {
                let (path, payload) = (path.clone(), payload.clone());
                std::thread::spawn(move || write_atomic(&path, &payload).unwrap())
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        let final_text = std::fs::read_to_string(&path).unwrap();
        assert!(
            payloads.contains(&final_text),
            "final file is a mix of writers"
        );
        assert_eq!(leftovers(&dir), ["backup-maximum.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_failed_publish_cleans_temp_and_keeps_original() {
        // Destination is an existing folder: the publish must fail, the
        // folder stays, and no temp file is left beside it.
        let dir = scratch("failed");
        let path = dir.join("config.toml");
        std::fs::create_dir(&path).unwrap();
        assert!(write_atomic(&path, "never lands").is_err());
        assert!(path.is_dir());
        assert_eq!(leftovers(&dir), ["config.toml"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_removes_only_foreign_pid_temps() {
        let dir = scratch("stale-temps");
        let own = std::process::id();
        let foreign = own.wrapping_add(1);
        // Orphan from a dead earlier copy: goes.
        std::fs::write(dir.join(format!("config.toml.tmp-{foreign}-0")), b"x").unwrap();
        std::fs::write(dir.join(format!("state.json.tmp-{foreign}-3")), b"x").unwrap();
        // This process may still be writing it: stays.
        std::fs::write(dir.join(format!("config.toml.tmp-{own}-0")), b"x").unwrap();
        // Not our temp shape at all: stays.
        std::fs::write(dir.join("config.toml.tmp-abc-0"), b"x").unwrap();
        std::fs::write(dir.join("config.toml"), b"x").unwrap();
        // A user file matching the temp shape is not ours: stays.
        std::fs::write(dir.join(format!("notes.tmp-{foreign}-1")), b"x").unwrap();
        // A directory wearing a temp name is never removed.
        std::fs::create_dir(dir.join(format!("x.tmp-{foreign}-0"))).unwrap();
        assert_eq!(cleanup_stale_atomic_temps(&dir), 2);
        assert_eq!(
            leftovers(&dir),
            [
                "config.toml".to_string(),
                format!("config.toml.tmp-{own}-0"),
                "config.toml.tmp-abc-0".to_string(),
                format!("notes.tmp-{foreign}-1"),
                format!("x.tmp-{foreign}-0"),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_bad_path_never_overwrites_oldest_backup() {
        let dir = scratch("bad-path-full");
        let path = dir.join("config.toml");
        let first = path.with_extension("toml.bad");
        // Normal case: first free numbered slot.
        assert_eq!(unique_bad_path(&path), first);
        std::fs::write(&first, b"oldest").unwrap();
        assert_eq!(unique_bad_path(&path), path.with_extension("toml.bad2"));
        // All 999 numbered slots taken: the old code returned `first`,
        // so the next broken config overwrote the oldest backup.
        for n in 2..1000 {
            std::fs::write(path.with_extension(format!("toml.bad{n}")), b"x").unwrap();
        }
        let unique = unique_bad_path(&path);
        assert_ne!(unique, first);
        assert!(!unique.exists());
        // A second exhausted call is still a fresh name.
        std::fs::write(&unique, b"x").unwrap();
        let unique2 = unique_bad_path(&path);
        assert_ne!(unique2, unique);
        assert_ne!(unique2, first);
        assert!(!unique2.exists());
        // The oldest backup survived untouched.
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "oldest");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_backup_copies_config_and_keeps_earlier_backup() {
        let dir = scratch("reset-backup");
        let path = dir.join("config.toml");
        std::fs::write(&path, "custom = true").unwrap();
        // First reset backup: the original content, original untouched.
        let first = backup_config_file(&path).unwrap().unwrap();
        assert_eq!(first, path.with_extension("toml.bak"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "custom = true");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "custom = true");
        // Second reset: the earlier backup survives, numbered slot used.
        let second = backup_config_file(&path).unwrap().unwrap();
        assert_eq!(second, path.with_extension("toml.bak2"));
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "custom = true");
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "custom = true");
        // No config file yet (fresh install): nothing to back up, no error.
        let missing = dir.join("other.toml");
        assert_eq!(backup_config_file(&missing).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_sibling_bad_never_overwrites_oldest_backup() {
        let dir = scratch("sibling-bad-full");
        let path = dir.join("state.json");
        let first = path.with_file_name("state.json.bad");
        // Normal case: first free numbered slot.
        assert_eq!(unique_sibling_bad(&path), first);
        std::fs::write(&first, b"oldest").unwrap();
        assert_eq!(
            unique_sibling_bad(&path),
            path.with_file_name("state.json.bad2")
        );
        // All 999 numbered slots taken: the old code returned `first`,
        // so the next broken state overwrote the oldest backup.
        for n in 2..1000 {
            std::fs::write(path.with_file_name(format!("state.json.bad{n}")), b"x").unwrap();
        }
        let unique = unique_sibling_bad(&path);
        assert_ne!(unique, first);
        assert!(!unique.exists());
        // A second exhausted call is still a fresh name.
        std::fs::write(&unique, b"x").unwrap();
        let unique2 = unique_sibling_bad(&path);
        assert_ne!(unique2, unique);
        assert_ne!(unique2, first);
        assert!(!unique2.exists());
        // The oldest backup survived untouched.
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "oldest");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dedup_input_never_adopts_or_deletes_unrecorded_same_named_plans() {
        let scheme = |guid: &str, name: &str| (guid.to_string(), name.to_string());
        let fresh = "11111111-1111-1111-1111-111111111111";
        let recorded_eff = "22222222-2222-2222-2222-222222222222";
        let recorded_dup = "33333333-3333-3333-3333-333333333333";
        let user_max = "44444444-4444-4444-4444-444444444444";
        let user_eff = "55555555-5555-5555-5555-555555555555";
        let schemes = vec![
            scheme(BALANCED_GUID, "Balanced"),
            scheme(fresh, "AetherMode Maximum"),
            scheme(user_max, "AetherMode Maximum"),
            scheme(recorded_dup, "AetherMode Efficient"),
            scheme(recorded_eff, "AetherMode Efficient"),
            scheme(user_eff, "AetherMode Efficient"),
        ];
        let recorded = vec![recorded_dup.to_string(), recorded_eff.to_string()];
        let (input, unrecorded) = dedup_input_schemes(&schemes, &recorded, fresh);
        assert_eq!(
            unrecorded,
            vec![
                scheme(user_max, "AetherMode Maximum"),
                scheme(user_eff, "AetherMode Efficient"),
            ]
        );
        // Recorded keeper preferred, recorded duplicate deleted,
        // unrecorded plans in neither list: exactly-two holds for
        // recorded plans and the user's plans are untouched.
        let dedup = plan_dedup(
            &input,
            Mode::Maximum,
            fresh,
            Some(fresh),
            &recorded,
            BALANCED_GUID,
        );
        assert_eq!(dedup.keep_maximum.as_deref(), Some(fresh));
        assert_eq!(dedup.keep_efficient.as_deref(), Some(recorded_eff));
        assert_eq!(dedup.delete, vec![recorded_dup.to_string()]);
        // No recorded other-mode plan: keeper is None (caller
        // creates a companion) instead of adopting the user's
        // same-named plan and recording it for rollback deletion.
        let (input, unrecorded) = dedup_input_schemes(&schemes, &[], fresh);
        assert_eq!(unrecorded.len(), 4);
        let dedup = plan_dedup(&input, Mode::Maximum, fresh, Some(fresh), &[], user_max);
        assert_eq!(dedup.keep_efficient, None);
        assert!(dedup.delete.is_empty(), "{:?}", dedup.delete);
        // An unrecorded same-named rollback target is neither
        // deleted nor retargeted away from.
        assert_eq!(dedup.rollback_target, None);
        // Protected built-ins stay in the input for reporting.
        let schemes = vec![scheme(BALANCED_GUID, "AetherMode Maximum")];
        let (input, unrecorded) = dedup_input_schemes(&schemes, &[], fresh);
        assert_eq!(input.len(), 1);
        assert!(unrecorded.is_empty());
    }

    #[test]
    fn failed_duplicate_deletes_stay_recorded_for_rollback() {
        let created = vec!["aaaa".to_string(), "bbbb".to_string()];
        let failed = vec!["CCCC".to_string(), "bbbb".to_string()];
        let (merged, overflow) = merge_failed_plan_deletes(&created, &failed);
        assert_eq!(merged, vec!["aaaa", "bbbb", "CCCC"]);
        assert_eq!(overflow, 0);
        // Snapshot cap: overflow is counted, never silently dropped.
        let many: Vec<String> = (0..20).map(|n| format!("guid-{n}")).collect();
        let (merged, overflow) = merge_failed_plan_deletes(&created, &many);
        assert_eq!(merged.len(), 16);
        assert_eq!(overflow, 6);
    }

    #[test]
    fn hive_classification_fails_closed() {
        assert_eq!(classify_hive("HKCU"), Some(HiveKind::CurrentUser));
        assert_eq!(classify_hive("hklm"), Some(HiveKind::LocalMachine));
        assert_eq!(
            classify_hive(r"HKU\S-1-5-21-1-2-3-1001"),
            Some(HiveKind::UsersSid("S-1-5-21-1-2-3-1001".into()))
        );
        // Unknown names never fall back to HKCU, and no path can
        // be spliced under HKEY_USERS.
        for bad in [
            "",
            "HKCR",
            "HKU",
            r"HKU\evil",
            r"HKU\S-1-5-21-1-2-3-1001\..\SAM",
            "HKCU ",
            "HKEY_CURRENT_USER",
        ] {
            assert_eq!(classify_hive(bad), None, "{bad}");
        }
    }

    #[test]
    fn directx_global_expands_to_interactive_hive_like_per_app() {
        let global = RegWrite {
            hive: "HKCU".into(),
            key: GPU_PREF_KEY.into(),
            value: DIRECTX_GLOBAL_VALUE.into(),
            val: Some(RegVal::Str("SwapEffectUpgradeEnable=1;".into())),
            label: "Windowed games flip model on".into(),
        };
        let other = RegWrite {
            hive: "HKCU".into(),
            key: r"Software\Microsoft\GameBar".into(),
            value: "AutoGameModeEnabled".into(),
            val: Some(RegVal::Dword(1)),
            label: "Game Mode on".into(),
        };
        let hives = vec!["HKCU".to_string(), r"HKU\S-1-5-21-1-2-3-1001".to_string()];
        let expanded = expand_directx_global_writes(vec![global, other], &hives);
        assert_eq!(expanded.len(), 3);
        assert_eq!(&*expanded[0].hive, "HKCU");
        assert_eq!(&*expanded[1].hive, r"HKU\S-1-5-21-1-2-3-1001");
        assert_eq!(expanded[1].value, DIRECTX_GLOBAL_VALUE);
        assert_eq!(&*expanded[2].hive, "HKCU");
        // Single hive: unchanged.
        let expanded = expand_directx_global_writes(
            vec![RegWrite {
                hive: "HKCU".into(),
                key: GPU_PREF_KEY.into(),
                value: DIRECTX_GLOBAL_VALUE.into(),
                val: None,
                label: "x".into(),
            }],
            &["HKCU".to_string()],
        );
        assert_eq!(expanded.len(), 1);
    }

    #[test]
    fn unknown_interactive_user_warns_instead_of_silent_success() {
        let me = Some("S-1-5-21-1-2-3-1001");
        let admin = Some("S-1-5-21-1-2-3-500");
        // Same user, or different admin with the signed-in hive
        // also targeted: proven, no warning.
        assert!(gpu_pref_hive_warning_for(me, me).is_none());
        assert!(gpu_pref_hive_warning_for(admin, me).is_none());
        // Either side unknown, or an unusable interactive SID:
        // HKCU cannot be proven to be the signed-in user's hive.
        assert!(gpu_pref_hive_warning_for(admin, None).is_some());
        assert!(gpu_pref_hive_warning_for(None, me).is_some());
        assert!(gpu_pref_hive_warning_for(None, None).is_some());
        assert!(gpu_pref_hive_warning_for(admin, Some(r"evil\..\SAM")).is_some());
    }

    #[test]
    fn publish_retry_only_on_transient_locks() {
        assert!(publish_retryable(5));
        assert!(publish_retryable(32));
        assert!(!publish_retryable(2));
        assert!(!publish_retryable(3));
        assert!(!publish_retryable(112));
    }

    #[test]
    fn state_salvage_keeps_readable_fields_and_names_bad_ones() {
        // One wrong-typed field must not reset the whole state.
        let (state, bad) =
            parse_state(r#"{"last_mode":"Efficient","verify_ok":true,"theme":7,"scan_seen":true}"#)
                .unwrap();
        assert_eq!(state.last_mode.as_deref(), Some("Efficient"));
        assert!(state.verify_ok);
        assert!(state.scan_seen);
        assert_eq!(state.theme, "dark");
        assert_eq!(bad, ["theme"]);
        // An unknown mode name is one bad field, not a lost state.
        let (state, bad) = parse_state(r#"{"last_mode":"Turbo","theme":"light"}"#).unwrap();
        assert_eq!(state.last_mode, None);
        assert_eq!(state.theme, "light");
        assert_eq!(bad, ["last_mode"]);
        // Truncated or non-object text is unsalvageable, never guessed.
        assert!(parse_state(r#"{"last_mode":"Max"#).is_none());
        assert!(parse_state("[1,2]").is_none());
        assert!(parse_state("").is_none());
    }

    #[test]
    fn broken_state_is_backed_up_healed_and_legacy_still_tried() {
        let dir = scratch("state-heal");
        let path = dir.join("state.json");
        std::fs::write(&path, r#"{"last_mode":"Maximum","theme":7}"#).unwrap();
        let (state, notes) = load_state_from(std::slice::from_ref(&dir));
        assert_eq!(state.last_mode.as_deref(), Some("Maximum"));
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("theme"), "{}", notes[0]);
        // Original preserved aside, file itself repaired and clean.
        assert_eq!(
            std::fs::read_to_string(dir.join("state.json.bad")).unwrap(),
            r#"{"last_mode":"Maximum","theme":7}"#
        );
        let (again, notes) = load_state_from(std::slice::from_ref(&dir));
        assert_eq!(again.last_mode.as_deref(), Some("Maximum"));
        assert!(notes.is_empty());
        // Unsalvageable stable copy falls through to a readable legacy.
        let legacy = scratch("state-legacy");
        std::fs::write(&path, "not json").unwrap();
        std::fs::write(
            legacy.join("state.json"),
            r#"{"last_mode":"Efficient","scan_seen":true}"#,
        )
        .unwrap();
        let (state, notes) = load_state_from(&[dir.clone(), legacy.clone()]);
        assert_eq!(state.last_mode.as_deref(), Some("Efficient"));
        assert!(state.scan_seen);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(dir.join("state.json.bad2").is_file());
        // Healed from legacy: a second load makes no new .bad copy.
        let (again, notes) = load_state_from(&[dir.clone(), legacy.clone()]);
        assert_eq!(again.last_mode.as_deref(), Some("Efficient"));
        assert!(notes.is_empty(), "{notes:?}");
        assert!(!dir.join("state.json.bad3").exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&legacy);
    }

    #[test]
    fn unreadable_stable_state_is_healed_from_partially_readable_legacy() {
        // Gap: the clean-legacy branch heals an unreadable stable file,
        // but the partially-readable-legacy branch returned without
        // touching it — so every launch copied another .bad beside the
        // stable file and the stable copy never healed.
        let dir = scratch("state-heal-partial");
        let legacy = scratch("state-legacy-partial");
        std::fs::write(dir.join("state.json"), "not json").unwrap();
        std::fs::write(
            legacy.join("state.json"),
            r#"{"last_mode":"Efficient","theme":7}"#,
        )
        .unwrap();
        let (state, notes) = load_state_from(&[dir.clone(), legacy.clone()]);
        assert_eq!(state.last_mode.as_deref(), Some("Efficient"));
        assert!(
            notes
                .iter()
                .any(|n| n.contains("repaired from the readable older copy")),
            "{notes:?}"
        );
        // Stable file now holds the salvaged state, not the garbage.
        let (again, notes) = load_state_from(&[dir.clone(), legacy.clone()]);
        assert_eq!(again.last_mode.as_deref(), Some("Efficient"));
        assert!(notes.is_empty(), "{notes:?}");
        assert!(!dir.join("state.json.bad2").exists());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&legacy);
    }

    #[test]
    fn mutex_decision_never_fails_open() {
        // Own only with a fresh handle.
        assert_eq!(mutex_decision(false, 0, false, false), MutexDecision::Own);
        // Existing mutex: already running, wait-launch retries.
        assert_eq!(
            mutex_decision(false, 183, false, false),
            MutexDecision::AlreadyRunning
        );
        assert_eq!(
            mutex_decision(false, 183, true, false),
            MutexDecision::Retry
        );
        assert_eq!(
            mutex_decision(false, 183, true, true),
            MutexDecision::AlreadyRunning
        );
        // Null handle (access denied etc.) never owns.
        assert_eq!(
            mutex_decision(true, 5, false, false),
            MutexDecision::AlreadyRunning
        );
        assert_eq!(mutex_decision(true, 5, true, false), MutexDecision::Retry);
    }

    #[test]
    fn save_state_preserves_broken_existing_file() {
        let dir = scratch("state-save-broken");
        let path = dir.join("state.json");
        std::fs::write(&path, "not json at all").unwrap();
        let state = AppState {
            last_mode: Some("Maximum".into()),
            ..Default::default()
        };
        save_state_to(&path, &state).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("state.json.bad")).unwrap(),
            "not json at all"
        );
        let (loaded, notes) = load_state_from(std::slice::from_ref(&dir));
        assert_eq!(loaded.last_mode.as_deref(), Some("Maximum"));
        assert!(notes.is_empty());
        // A clean existing file is overwritten with no new .bad copy.
        save_state_to(&path, &state).unwrap();
        assert!(!dir.join("state.json.bad2").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_atomic_never_truncates_preplanted_temp_symlink() {
        let dir = scratch("atomic-symlink");
        let target = dir.join("config.toml");
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, "keep me").unwrap();
        // Plant symlinks at every predictable temp name the old
        // implementation would have used, plus the first unique one.
        for name in [
            "config.toml.tmp",
            &format!(".config.toml.tmp-{}-0", std::process::id()),
        ] {
            std::os::unix::fs::symlink(&victim, dir.join(name)).unwrap();
        }
        write_atomic(&target, "new content").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new content");
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reg_decode_is_exact_or_refused() {
        let wide =
            |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(|c| c.to_le_bytes()).collect() };
        // Exact values round-trip, embedded trailing NUL kept.
        assert_eq!(
            decode_reg_value(4, &7u32.to_le_bytes()),
            Ok(RegVal::Dword(7))
        );
        assert_eq!(
            decode_reg_value(1, &wide("GpuPreference=2;\0")),
            Ok(RegVal::Str("GpuPreference=2;".into()))
        );
        assert_eq!(
            decode_reg_value(1, &wide("x\0\0")),
            Ok(RegVal::Str("x\0".into()))
        );
        // Interior empty multi-string entries survive.
        assert_eq!(
            decode_reg_value(7, &wide("a\0\0b\0\0")),
            Ok(RegVal::MultiStr(vec!["a".into(), "".into(), "b".into()]))
        );
        assert_eq!(
            decode_reg_value(7, &wide("\0\0")),
            Ok(RegVal::MultiStr(vec![]))
        );
        // Malformed widths are refused, never padded or truncated.
        assert!(decode_reg_value(4, &[1, 2]).is_err());
        assert!(decode_reg_value(4, &[1, 2, 3, 4, 5]).is_err());
        assert!(decode_reg_value(11, &[1; 7]).is_err());
        assert!(decode_reg_value(1, &[b'a', 0, b'b']).is_err());
        // Binary stays byte for byte; unrepresentable types refuse.
        assert_eq!(decode_reg_value(3, &[9, 8]), Ok(RegVal::Binary(vec![9, 8])));
        assert!(decode_reg_value(0, &[9, 8]).is_err());
        assert!(decode_reg_value(6, &[9, 8]).is_err());
    }

    #[test]
    fn reg_target_never_truncates_at_nul() {
        assert!(reg_target_sane(r"Software\App", Some("Value")));
        assert!(reg_target_sane(r"Software\App", None));
        assert!(!reg_target_sane("Software\0Evil", Some("Value")));
        assert!(!reg_target_sane(r"Software\App", Some("Val\0ue")));
        assert!(!reg_target_sane("", Some("Value")));
        assert!(!reg_target_sane(r"Software\App", Some("")));
    }

    #[test]
    fn gpu_pref_zero_readback_and_still_ours() {
        // Preference 0 is not persisted: absent or tokenless
        // with siblings present proves the write landed.
        assert!(gpu_pref_readback_ok(0, "GpuPreference=0;", None));
        assert!(gpu_pref_readback_ok(
            0,
            "AutoHDREnable=1;GpuPreference=0;",
            Some("AutoHDREnable=1;")
        ));
        // Siblings erased by an override is not success.
        assert!(!gpu_pref_readback_ok(
            0,
            "AutoHDREnable=1;GpuPreference=0;",
            None
        ));
        assert!(!gpu_pref_readback_ok(2, "GpuPreference=2;", None));
        assert!(!gpu_pref_readback_ok(
            2,
            "AutoHDREnable=1;GpuPreference=2;",
            Some("GpuPreference=2;")
        ));
        assert!(gpu_pref_readback_ok(
            2,
            "AutoHDREnable=1;GpuPreference=2;",
            Some("GpuPreference=2;AutoHDREnable=1;")
        ));
        // Our pref-0 write reading back absent is still ours,
        // so the captured original is not lost; a newer manual
        // preference is not ours.
        assert!(gpu_last_written_still_ours("GpuPreference=0;", None));
        assert!(gpu_last_written_still_ours(
            "GpuPreference=0;",
            Some("AutoHDREnable=1;")
        ));
        assert!(!gpu_last_written_still_ours(
            "GpuPreference=0;",
            Some("GpuPreference=2;")
        ));
        assert!(!gpu_last_written_still_ours("GpuPreference=2;", None));
    }

    #[test]
    fn gpu_readback_signed_in_hive_wins_even_when_absent() {
        let entry = |hive: &str, data: Option<&str>| {
            (
                hive.to_string(),
                "C:\\app.exe".to_string(),
                data.map(str::to_string),
            )
        };
        // HKCU-only: that copy is the answer.
        assert_eq!(
            gpu_readback_from_entries(&[entry("HKCU", Some("GpuPreference=2;"))]),
            Some(2)
        );
        // Signed-in HKU targeted and absent: no preference for
        // their apps, whatever the admin HKCU holds.
        assert_eq!(
            gpu_readback_from_entries(&[
                entry("HKCU", Some("GpuPreference=2;")),
                entry("HKU\\S-1-5-21-1-2-3-1001", None),
            ]),
            None
        );
        assert_eq!(
            gpu_readback_from_entries(&[
                entry("HKCU", Some("GpuPreference=2;")),
                entry("HKU\\S-1-5-21-1-2-3-1001", Some("GpuPreference=1;")),
            ]),
            Some(1)
        );
    }

    #[test]
    fn interactive_sid_rejects_service_accounts() {
        assert!(is_interactive_user_sid("S-1-5-21-1-2-3-1001"));
        assert!(!is_interactive_user_sid("S-1-5-18"));
        assert!(!is_interactive_user_sid("S-1-5-19"));
        assert!(!is_interactive_user_sid("S-1-5-20"));
        assert!(!is_interactive_user_sid(r"evil\..\SAM"));
        // A service interactive SID warns instead of targeting
        // its hive as the signed-in user's.
        assert!(gpu_pref_hive_warning_for(Some("S-1-5-21-1-2-3-500"), Some("S-1-5-18")).is_some());
    }

    #[test]
    fn scheme_list_validation_collapses_exact_duplicates_only() {
        let scheme = |guid: &str, name: &str| (guid.to_string(), name.to_string());
        let a = "11111111-1111-1111-1111-111111111111";
        let b = "22222222-2222-2222-2222-222222222222";
        // Exact duplicate: one plan, counted once.
        assert_eq!(
            validate_scheme_list(vec![
                scheme(a, "AetherMode Maximum"),
                scheme(a, "AetherMode Maximum"),
                scheme(b, "Balanced"),
            ])
            .map(|list| list.len()),
            Some(2)
        );
        // Same GUID, different names: enumeration unbelievable.
        assert!(validate_scheme_list(
            vec![scheme(a, "AetherMode Maximum"), scheme(a, "Balanced"),]
        )
        .is_none());
        // Zero and malformed GUIDs never enter a decision.
        assert!(
            validate_scheme_list(vec![scheme("00000000-0000-0000-0000-000000000000", "Zero")])
                .is_none()
        );
        assert!(validate_scheme_list(vec![scheme("not-a-guid", "Nope")]).is_none());
    }

    #[test]
    fn directx_rollback_restores_only_its_flag() {
        // Sibling changed after apply survives rollback.
        assert_eq!(
            restore_directx_global(
                Some("SwapEffectUpgradeEnable=0;AutoHDREnable=0;"),
                Some("SwapEffectUpgradeEnable=1;AutoHDREnable=1;"),
            ),
            Some("SwapEffectUpgradeEnable=0;AutoHDREnable=1;".into())
        );
        // Flag absent before: stripped, siblings stay.
        assert_eq!(
            restore_directx_global(None, Some("SwapEffectUpgradeEnable=1;VRR=1;")),
            Some("VRR=1;".into())
        );
        // Nothing before or after: value deleted.
        assert_eq!(
            restore_directx_global(None, Some("SwapEffectUpgradeEnable=1;")),
            None
        );
        // Flag present before, value deleted since: restored.
        assert_eq!(
            restore_directx_global(Some("SwapEffectUpgradeEnable=1;"), None),
            Some("SwapEffectUpgradeEnable=1;".into())
        );
    }

    #[test]
    fn preserve_broken_file_keeps_every_distinct_copy_once() {
        let dir = scratch("preserve-broken");
        let path = dir.join("gpu-pref-originals.json");
        std::fs::write(&path, "broken one").unwrap();
        preserve_broken_file(&path);
        preserve_broken_file(&path);
        // Same broken bytes preserved once, not piled up per load.
        assert_eq!(
            std::fs::read_to_string(dir.join("gpu-pref-originals.json.bad")).unwrap(),
            "broken one"
        );
        assert!(!dir.join("gpu-pref-originals.json.bad2").exists());
        // A second, different broken file is preserved too, and
        // the first copy survives.
        std::fs::write(&path, "broken two").unwrap();
        preserve_broken_file(&path);
        preserve_broken_file(&path);
        assert_eq!(
            std::fs::read_to_string(dir.join("gpu-pref-originals.json.bad")).unwrap(),
            "broken one"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("gpu-pref-originals.json.bad2")).unwrap(),
            "broken two"
        );
        assert!(!dir.join("gpu-pref-originals.json.bad3").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exe_path_gate() {
        assert!(is_exe_path(r"C:\Apps\Discord.exe"));
        assert!(is_exe_path(r"C:\Apps\Discord.EXE"));
        assert!(!is_exe_path(r"C:\Apps\run.bat"));
        assert!(!is_exe_path(r"C:\Apps\run.cmd"));
        assert!(!is_exe_path(r"C:\Apps\Discord"));
        assert!(!is_exe_path(r"C:\Apps\Discord.exe\evil"));
    }

    #[test]
    fn home_choice_pins_existing_beside_config() {
        // Beside config exists, no fallback config, beside not
        // writable (read-only portable folder): beside still wins
        // so the config is loaded, not ignored for defaults.
        assert!(prefer_beside_home(true, false, false));
        assert!(prefer_beside_home(true, false, true));
        // Both exist: fallback wins either way (elevation flip).
        assert!(!prefer_beside_home(true, true, true));
        assert!(!prefer_beside_home(true, true, false));
        // No config anywhere: writability decides.
        assert!(prefer_beside_home(false, false, true));
        assert!(!prefer_beside_home(false, false, false));
    }

    #[test]
    fn plan_delete_fails_closed_on_unreadable_active() {
        let candidate = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        assert!(!plan_delete_allowed(None, candidate));
        assert!(!plan_delete_allowed(
            Some("AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE"),
            candidate
        ));
        assert!(plan_delete_allowed(Some(BALANCED_GUID), candidate));
        // A padded snapshot GUID naming the active plan is the
        // active plan: padding never makes it deletable.
        assert!(!plan_delete_allowed(
            Some(candidate),
            &format!("  {}  ", candidate.to_ascii_uppercase())
        ));
        assert!(!plan_delete_allowed(
            Some(&format!(" {candidate} ")),
            candidate
        ));
    }

    #[test]
    fn storage_bus_labels_raid_and_spaces() {
        assert_eq!(storage_bus_label(8, None).1, "RAID");
        assert_eq!(storage_bus_label(16, None).1, "Storage Spaces");
        assert_eq!(storage_bus_label(17, None).0, StorageKind::Nvme);
        assert_eq!(storage_bus_label(11, Some(true)).0, StorageKind::Hdd);
        assert_eq!(storage_bus_label(99, None).1, "");
    }

    #[test]
    fn mode_plan_count_explained_excess_is_exact() {
        assert!(mode_plan_count_ok(Some(1), Some(1), 0, 0));
        // One unrecorded user Maximum beside the recorded pair.
        assert!(mode_plan_count_ok(Some(2), Some(1), 1, 0));
        // Unexplained duplicate still fails; unreadable fails.
        assert!(!mode_plan_count_ok(Some(2), Some(1), 0, 0));
        assert!(!mode_plan_count_ok(None, Some(1), 0, 0));
        assert!(!mode_plan_count_ok(Some(0), Some(1), 0, 0));
    }

    #[test]
    fn rollback_hive_rejects_proven_different_user() {
        let current = Some("S-1-5-21-1-2-3-1001");
        let interactive = Some("S-1-5-21-1-2-3-1003");
        assert!(rollback_hive_allowed("HKCU", current, interactive));
        assert!(rollback_hive_allowed("HKLM", current, interactive));
        // Either known user of this session may be restored.
        assert!(rollback_hive_allowed(
            r"HKU\S-1-5-21-1-2-3-1001",
            current,
            interactive
        ));
        assert!(rollback_hive_allowed(
            r"hku\s-1-5-21-1-2-3-1003",
            current,
            interactive
        ));
        assert!(!rollback_hive_allowed(
            r"HKU\S-1-5-21-1-2-3-1002",
            current,
            interactive
        ));
        // Same user both sides (target-hive list would omit HKU):
        // another user's hive is still refused.
        assert!(!rollback_hive_allowed(
            r"HKU\S-1-5-21-1-2-3-1002",
            current,
            current
        ));
        // One SID known is enough to refuse a non-matching hive.
        assert!(!rollback_hive_allowed(
            r"HKU\S-1-5-21-1-2-3-1002",
            current,
            None
        ));
        assert!(!rollback_hive_allowed(
            r"HKU\S-1-5-21-1-2-3-1002",
            None,
            interactive
        ));
        // Both unknown: not stranded.
        assert!(rollback_hive_allowed(
            r"HKU\S-1-5-21-1-2-3-1002",
            None,
            None
        ));
    }

    #[test]
    fn cap_prune_never_untracks_active_or_new_plan() {
        let recorded: Vec<String> = (0..18)
            .map(|i| format!("{{00000000-0000-0000-0000-{i:012}}}"))
            .collect();
        let active = recorded[0].clone();
        let new = recorded[17].clone();
        // Oldest is active: it is skipped, the next oldest go
        // first, and the just-created plan is never a candidate.
        let candidates = cap_prune_candidates(&recorded, Some(&active), &new);
        assert_eq!(candidates.len(), 16);
        assert_eq!(candidates[0], recorded[1]);
        assert!(!candidates.contains(&active));
        assert!(!candidates.contains(&new));
        // Active unreadable: nothing may be pruned, so the caller
        // aborts with every plan still recorded.
        assert!(cap_prune_candidates(&recorded, None, &new).is_empty());
        // Padded active GUID still protects its plan.
        let padded = format!("  {active}  ");
        assert!(!cap_prune_candidates(&recorded, Some(&padded), &new).contains(&active));
    }

    #[test]
    fn pre_cleanup_batches_never_delete_unrecorded() {
        // Pair of 2: 14 duplicates fit the first recorded batch.
        assert_eq!(pre_cleanup_batch_len(2, 0, 30), 14);
        // All 14 deleted: the next batch records the rest.
        assert_eq!(pre_cleanup_batch_len(2, 0, 16), 14);
        assert_eq!(pre_cleanup_batch_len(2, 0, 2), 2);
        // Failures stay recorded and shrink the next batch.
        assert_eq!(pre_cleanup_batch_len(2, 10, 30), 4);
        // Failures fill the record: no further deletion may run.
        assert_eq!(pre_cleanup_batch_len(2, 14, 30), 0);
        assert_eq!(pre_cleanup_batch_len(1, 15, 30), 0);
        assert_eq!(pre_cleanup_batch_len(2, 0, 0), 0);
    }

    #[test]
    fn expand_type_follows_source_not_or() {
        // Original present: its type wins both ways.
        assert!(restore_expand_type(true, true, false));
        assert!(!restore_expand_type(true, false, true));
        // No original: the current value's type stands.
        assert!(restore_expand_type(false, true, true));
        assert!(!restore_expand_type(false, true, false));
        // Snapshot branches: still-ours carries the original type
        // even when current text is identical under the other
        // type; a newer manual change carries the current type;
        // no last-written proof carries the original type.
        let text = Some("GpuPreference=1;");
        assert!(snapshot_expand_type(
            text,
            Some("GpuPreference=2;"),
            Some("GpuPreference=2;"),
            true,
            false
        ));
        assert!(!snapshot_expand_type(
            text,
            Some("GpuPreference=2;"),
            Some("GpuPreference=2;"),
            false,
            true
        ));
        assert!(snapshot_expand_type(
            text,
            Some("GpuPreference=2;"),
            Some("GpuPreference=1;"),
            false,
            true
        ));
        assert!(snapshot_expand_type(text, None, None, true, false));
        // No original captured: stripped current keeps its type.
        assert!(snapshot_expand_type(
            None,
            Some("GpuPreference=2;"),
            Some("GpuPreference=2;AutoHDR=1;"),
            false,
            true
        ));
    }

    #[test]
    fn decode_reg_value_refuses_unpaired_surrogate() {
        // "A" + unpaired high surrogate + NUL, REG_SZ.
        let buf: Vec<u8> = [0x41u16, 0xD800, 0x0000]
            .iter()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert!(decode_reg_value(1, &buf).is_err());
        assert!(decode_reg_value(2, &buf).is_err());
        assert!(decode_reg_value(7, &buf).is_err());
        // Valid pair still decodes exactly.
        let ok: Vec<u8> = "A\u{1F600}\0"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(
            decode_reg_value(1, &ok).unwrap(),
            RegVal::Str("A\u{1F600}".to_string())
        );
    }

    #[test]
    fn scheme_list_canonicalizes_guid_identity() {
        let guid = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        // Same plan, different case/whitespace, same name: one plan.
        let out = validate_scheme_list(vec![
            (guid.to_string(), "Maximum".to_string()),
            (
                format!("  {}  ", guid.to_ascii_uppercase()),
                "Maximum".to_string(),
            ),
        ])
        .unwrap();
        assert_eq!(out, vec![(guid.to_string(), "Maximum".to_string())]);
        // Same plan under two names: list untrustworthy.
        assert!(validate_scheme_list(vec![
            (guid.to_string(), "Maximum".to_string()),
            (guid.to_ascii_uppercase(), "Efficient".to_string()),
        ])
        .is_none());
    }

    #[test]
    fn gpu_original_expand_flag_round_trips() {
        let mut map = serde_json::Map::new();
        map.insert(
            r"hkcu|c:\apps\game.exe".to_string(),
            serde_json::json!({"original": "GpuPreference=1;", "last_written": "GpuPreference=2;", "original_expand": true}),
        );
        let (original, last, expand) = original_entry(&map, "HKCU", r"C:\Apps\Game.exe").unwrap();
        assert_eq!(original.as_deref(), Some("GpuPreference=1;"));
        assert_eq!(last.as_deref(), Some("GpuPreference=2;"));
        assert!(expand);
        // Legacy entry without the flag reads as REG_SZ.
        map.insert(
            r"hkcu|c:\apps\old.exe".to_string(),
            serde_json::json!({"original": "GpuPreference=1;", "last_written": null}),
        );
        assert!(!original_entry(&map, "HKCU", r"C:\Apps\Old.exe").unwrap().2);
    }
}
