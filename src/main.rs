//! Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.
//!
//! AetherMode: one-switch Maximum / Efficient power modes for any machine.
//! 100% pure Rust, native egui UI, no web, no scripts, no telemetry.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod core;
mod platform;
mod theme;
mod update;

// Hybrid-graphics opt-out (battery health/resource use): AetherMode is a
// 2D dashboard rendered with OpenGL (eframe glow), and on an Optimus /
// AMD switchable-graphics laptop the driver decides at process start
// which GPU renders the app. With no signal from the app it can route
// this OpenGL window to the discrete GPU, and the dashboard's 10 fps
// repaint then keeps that GPU awake the whole time the window is open
// — the app that promises "never wake dGPU" waking it itself, a prime
// suspect for the ~42 W Efficient discharge against 8-10 W expected.
// NVIDIA documents NvOptimusEnablement (Optimus Rendering Policies:
// the driver reads the export at startup; 0 = integrated) and AMD
// documents AmdPowerXpressRequestHighPerformance the same way (0 =
// power saving). Both are 0 here, so the app renders on the integrated
// GPU on hybrid machines; on a discrete-only desktop the exports are
// ignored. Windows-only: the symbols do not exist on other targets.
#[cfg(windows)]
#[no_mangle]
pub static NvOptimusEnablement: u32 = 0;
#[cfg(windows)]
#[no_mangle]
pub static AmdPowerXpressRequestHighPerformance: u32 = 0;

use core::*;
use egui::Stroke;
use egui_phosphor::regular as icons;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use theme::{
    BtnKind, Palette, ThemeKind, ThemePreference, CARD_GAP, CARD_HEADER_GAP, CONTROL_H, F, G1, G2,
    G3, G4, G5, G6, GLANCE_LABEL_W, GUTTER, H_CHIP, H_CTRL, H_CTRL_SM, H_GRAPH_CARD, H_HEADER,
    H_MODE_CARD, H_STATUS, H_STAT_CARD, LABEL_W, PAD_CARD, PAD_INSET, PAGE_PAD, ROW_H, R_CARD,
    R_CTRL, SIDEBAR_W, SWITCH_ROW_H, TWO_COL_MIN_W, VALUE_W,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Dashboard,
    Scan,
    Log,
    Settings,
    Diagnostics,
    About,
}

impl Tab {
    fn title(self) -> &'static str {
        match self {
            Tab::Dashboard => "Dashboard",
            Tab::Scan => "Scan",
            Tab::Log => "Live log",
            Tab::Settings => "Settings",
            Tab::Diagnostics => "Diagnostics",
            Tab::About => "About",
        }
    }
    fn id_label(self) -> &'static str {
        match self {
            Tab::Dashboard => "dashboard",
            Tab::Scan => "scan",
            Tab::Log => "log",
            Tab::Settings => "settings",
            Tab::Diagnostics => "diagnostics",
            Tab::About => "about",
        }
    }
    fn from_label(s: &str) -> Tab {
        match s {
            "scan" => Tab::Scan,
            "log" => Tab::Log,
            "settings" => Tab::Settings,
            "diagnostics" => Tab::Diagnostics,
            "about" => Tab::About,
            _ => Tab::Dashboard,
        }
    }
    /// Ctrl+digit accelerator, numbered in sidebar order so the key
    /// always matches the row the user sees.
    fn shortcut(self) -> &'static str {
        match self {
            Tab::Dashboard => "Ctrl+1",
            Tab::Scan => "Ctrl+2",
            Tab::Settings => "Ctrl+3",
            Tab::Log => "Ctrl+4",
            Tab::Diagnostics => "Ctrl+5",
            Tab::About => "Ctrl+6",
        }
    }
}

/// Pages in sidebar order: the single order keyboard navigation and
/// the sidebar itself both follow, so they can never drift apart.
const NAV_TABS: [Tab; 6] = [
    Tab::Dashboard,
    Tab::Scan,
    Tab::Settings,
    Tab::Log,
    Tab::Diagnostics,
    Tab::About,
];

fn tab_for_digit(digit: u8) -> Option<Tab> {
    NAV_TABS.get(digit.checked_sub(1)? as usize).copied()
}

fn cycled_tab(current: Tab, forward: bool) -> Tab {
    let i = NAV_TABS.iter().position(|t| *t == current).unwrap_or(0);
    let n = NAV_TABS.len();
    NAV_TABS[if forward {
        (i + 1) % n
    } else {
        (i + n - 1) % n
    }]
}

/// What Ctrl+S does, decided in one place: never behind a modal, never
/// while a job runs (Apply saves first anyway), and a press with
/// nothing to save still answers instead of looking dead.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SaveKeyAction {
    Save,
    AlreadySaved,
    WaitForJob,
    Ignore,
}

fn save_key_action(dirty: bool, busy: bool, modal_open: bool) -> SaveKeyAction {
    if modal_open {
        SaveKeyAction::Ignore
    } else if busy {
        SaveKeyAction::WaitForJob
    } else if dirty {
        SaveKeyAction::Save
    } else {
        SaveKeyAction::AlreadySaved
    }
}

/// F1 opens the shortcut list, plain only: Ctrl, Alt or Shift with F1
/// belongs to Windows or the focused control, and never behind a modal.
/// What a window close does, decided in one place: a running job is
/// asked about first (its own warning), then unsaved settings, so
/// closing can never silently throw settings away. A confirmed
/// close (Save / Don't save / Close anyway already chosen) passes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CloseAction {
    Allow,
    AskBusy,
    AskUnsaved,
    /// An update is installing or reopening: closing is refused
    /// outright, with no "close anyway", until it finishes.
    BlockUpdate,
}

/// Backoff after consecutive hung sensor polls: 30 s, 60 s, then
/// 120 s cap. Abandoned hung threads stay bounded instead of one
/// new thread every 10 s for a whole session.
/// Consecutive hung sensor polls before auto-retry stops: each
/// abandoned worker may stay blocked in a hung driver forever, so
/// retrying every 120 s for a whole session leaks threads without
/// bound. A manual re-scan (detect) resets the count.
fn sensor_retry_allowed(timeouts: u32) -> bool {
    timeouts < 5
}

/// May the installed-update reopen proceed? Never while an apply/
/// rollback/detect worker or a background app restart runs
/// (closing mid-switch strands unknown state, and closing during
/// an app restart strands that app closed) and never twice once
/// restarting.
fn reopen_update_allowed(
    busy: bool,
    detecting: bool,
    notice_running: bool,
    phase: &UpdatePhase,
) -> bool {
    !busy && !detecting && !notice_running && !matches!(phase, UpdatePhase::Restarting)
}

/// Which worker owns the shared message channel. Apply and
/// Rollback mutate power settings; Detect and Drift only read.
/// Panic/disconnect recovery differs by kind, so the kind is
/// tracked typed instead of guessed from busy/detecting flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WorkerJob {
    Detect,
    Apply,
    Drift,
    Rollback,
}

impl WorkerJob {
    fn mutates(self) -> bool {
        matches!(self, WorkerJob::Apply | WorkerJob::Rollback)
    }

    /// What a panic in this job honestly means. A read-only job
    /// changed nothing and must not claim it may have, nor
    /// re-detect in a loop when detection itself died.
    fn panic_message(self) -> &'static str {
        match self {
            WorkerJob::Apply | WorkerJob::Rollback => {
                "A background task stopped unexpectedly. It may have partly changed power settings; re-detecting the current state."
            }
            WorkerJob::Detect => {
                "The background scan stopped unexpectedly. Nothing was changed. Press Re-scan to try again."
            }
            WorkerJob::Drift => {
                "The background drift check stopped unexpectedly. Nothing was changed."
            }
        }
    }

    fn disconnected_message(self) -> &'static str {
        match self {
            WorkerJob::Apply | WorkerJob::Rollback => {
                "Background task ended unexpectedly. It may have partly changed power settings; re-detecting the current state."
            }
            WorkerJob::Detect => {
                "The background scan ended unexpectedly. Nothing was changed. Press Re-scan to try again."
            }
            WorkerJob::Drift => {
                "The background drift check ended unexpectedly. Nothing was changed."
            }
        }
    }
}

/// Recovery after a worker panic/disconnect: only a mutating job
/// (Apply/Rollback) retires the verified claim and re-detects.
/// Detect/Drift report and stop. An unknown job while busy or
/// detecting fails closed as mutating.
fn worker_recovery_redetects(job: Option<WorkerJob>) -> bool {
    job.is_none_or(|job| job.mutates())
}

fn sensor_timeout_backoff(timeouts: u32) -> Duration {
    match timeouts {
        0 | 1 => Duration::from_secs(30),
        2 => Duration::from_secs(60),
        _ => Duration::from_secs(120),
    }
}

fn close_action(
    busy: bool,
    dirty: bool,
    confirmed: bool,
    update_busy: bool,
    update_installing: bool,
) -> CloseAction {
    if confirmed {
        CloseAction::Allow
    } else if update_installing {
        CloseAction::BlockUpdate
    } else if busy || update_busy {
        CloseAction::AskBusy
    } else if dirty {
        CloseAction::AskUnsaved
    } else {
        CloseAction::Allow
    }
}

/// Next modal button for Tab / Shift+Tab, trapped inside the
/// dialog. egui's own Tab focus movement is consumed before any
/// widget sees it, so this is the only mover and every button
/// stays reachable in both directions.
/// Lock egui's own focus movement on a modal button: egui records
/// Tab/arrow direction in begin_pass, before update() can consume
/// the keys, so consuming them later does not stop focus escaping
/// behind the dialog. The lock filter is the supported stop; the
/// manual trap then moves focus between dialog buttons only.
fn lock_modal_focus(ctx: &egui::Context, resp: &egui::Response) {
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            resp.id,
            egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        );
    });
}

fn modal_tab_target(focused: Option<usize>, count: usize, shift: bool) -> usize {
    if count == 0 {
        return 0;
    }
    match focused {
        Some(i) if i < count => {
            if shift {
                (i + count - 1) % count
            } else {
                (i + 1) % count
            }
        }
        _ => {
            if shift {
                count - 1
            } else {
                0
            }
        }
    }
}

/// Exact widths of the Save / Don't save / Cancel buttons: they and
/// their two gaps fill the 400 px dialog inner width exactly, each
/// at least the 120 px minimum Windows guidance names.
const CLOSE_UNSAVED_BUTTONS: [f32; 3] = [120.0, 132.0, 132.0];

fn help_key_opens(modal_open: bool, ctrl: bool, alt: bool, shift: bool) -> bool {
    !modal_open && !ctrl && !alt && !shift
}

/// Ctrl+F is the find key in Windows apps, so here it goes to the
/// Live log and puts the cursor in the filter box. Plain Ctrl only:
/// Ctrl+Shift+F and Alt combinations stay with Windows, and it never
/// fires behind a modal.
fn find_key_opens(modal_open: bool, alt: bool, shift: bool) -> bool {
    !modal_open && !alt && !shift
}

/// Esc on the Live log removes the filter term, as in a Windows
/// search box, but only when there is a term to remove: an Esc with
/// an empty filter is left alone, and no other page is affected.
/// F5 and Ctrl+R refresh the active window in Windows apps, so here
/// they re-scan this machine: the readings behind every page are
/// read again, and nothing is changed by reading them. Never behind
/// a modal, and a press while a scan or job already runs answers
/// instead of looking dead or starting a second scan.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RefreshKeyAction {
    Rescan,
    AlreadyScanning,
    WaitForJob,
    Ignore,
}

fn refresh_key_action(busy: bool, detecting: bool, modal_open: bool) -> RefreshKeyAction {
    if modal_open {
        RefreshKeyAction::Ignore
    } else if busy {
        RefreshKeyAction::WaitForJob
    } else if detecting {
        RefreshKeyAction::AlreadyScanning
    } else {
        RefreshKeyAction::Rescan
    }
}

fn esc_clears_log_filter(tab: Tab, filter_empty: bool, modal_open: bool) -> bool {
    tab == Tab::Log && !filter_empty && !modal_open
}

/// The three steps to a first applied mode, in order. The guide card
/// on Scan and Dashboard names all three up front, so a new user
/// knows what is coming and how little of it there is.
const GUIDE_STEPS: [&str; 3] = ["Scan this machine", "Pick a mode", "Apply and verify"];

/// The guide shows until a mode has been applied and verified or the
/// user hides it, whichever comes first. An install that already
/// applied a mode never sees it, and quitting before the first apply
/// resumes it next launch instead of losing the guidance for good.
/// Hiding it is not a dead end: asking for it again from About shows
/// it for this session only, without clearing the saved done flag,
/// so it never reappears on its own at the next launch.
fn guide_visible(guide_done: bool, last_mode: Option<&str>, reshown: bool) -> bool {
    reshown || (!guide_done && last_mode.is_none())
}

/// Which step the guide marks current on each page: Scan is step one,
/// the Dashboard mode cards and Apply button are steps two and three
/// together, so the Dashboard marks step two until a card is picked,
/// then step three — the pick is the only honest signal, the target
/// defaults to Maximum without any click. Other pages carry no guide.
fn guide_current_step(tab: Tab, target_picked: bool) -> Option<usize> {
    match tab {
        Tab::Scan => Some(0),
        Tab::Dashboard => Some(if target_picked { 2 } else { 1 }),
        _ => None,
    }
}

/// Exact width of one guide step cell: three equal cells and their
/// two gaps fill the row exactly, at any window width.
fn guide_step_width(row_w: f32) -> f32 {
    ((row_w - G2 * 2.0) / 3.0).max(0.0)
}

/// Every keyboard shortcut in one list, page rows generated from the
/// same sidebar order the keys follow, so the help can never name a
/// page or a digit the app does not use.
fn shortcut_help_rows() -> &'static [(&'static str, &'static str)] {
    // Page rows match NAV_TABS order; the unit test checks them
    // against the real tabs so this list can never drift.
    &[
        ("F1", "Show this list"),
        ("Ctrl+1", "Go to Dashboard"),
        ("Ctrl+2", "Go to Scan"),
        ("Ctrl+3", "Go to Settings"),
        ("Ctrl+4", "Go to Live log"),
        ("Ctrl+5", "Go to Diagnostics"),
        ("Ctrl+6", "Go to About"),
        ("Ctrl+Tab", "Next page"),
        ("Ctrl+Shift+Tab", "Previous page"),
        ("Ctrl+S", "Save settings"),
        ("Ctrl+F", "Find in the live log"),
        ("F5 / Ctrl+R", "Re-scan this machine"),
        ("Tab / Shift+Tab", "Move between controls"),
        ("Enter / Space", "Use the focused button or mode card"),
        (
            "Arrows / PgUp / PgDn / Home / End",
            "Adjust the focused slider",
        ),
        ("Esc", "Close a dialog, or clear the log filter"),
    ]
}

/// Short in-app help for the states a user can actually hit, one
/// symptom and one next step per line, so it can be scanned instead
/// of read. Every step names a control or page that exists; the
/// README carries the same steps for anyone not in the app.
const HELP_LINES: [&str; 6] = [
    "Apply is blocked: use Relaunch as administrator on the Dashboard. Scanning needs no admin.",
    "A value changed back: Check drift on the Dashboard names it, then apply the mode again.",
    "Want the old state back: Roll back on the Dashboard restores the snapshot from before the first apply.",
    "A reading says unknown: the machine did not report it, and unknown is never guessed. Diagnostics says what to check.",
    "An update failed: the old exe is restored. Download the new one from Releases instead.",
    "Still stuck: send the version above, your Windows version and the diagnostic report to @AskKawaBot, after removing anything personal.",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modal {
    None,
    Rollback,
    Reset,
    MaxOnBattery,
    CloseBusy,
    CloseUnsaved,
    ReloadSettings,
    Shortcuts,
    RestartApp,
}

enum Msg {
    Progress(String, f32),
    Done(Box<Report>),
    Detected(Box<Hardware>, CurrentMode),
    Drift(Vec<String>),
    RolledBack(Result<String, String>),
    Panicked(String),
}

struct Toast {
    text: String,
    ok: bool,
    until: Instant,
}

/// Update flow state, one place: the banner, badge, status line and
/// About card all read this, so they can never disagree. Download
/// progress is real bytes; failure keeps its reason and a retry.
#[derive(Clone, Debug, PartialEq)]
enum UpdatePhase {
    Idle,
    Checking,
    Available,
    Downloading { done: u64, total: u64 },
    Verifying,
    Installing,
    Restarting,
    UpToDate,
    Failed(String),
}

impl UpdatePhase {
    fn busy(&self) -> bool {
        matches!(
            self,
            UpdatePhase::Checking
                | UpdatePhase::Downloading { .. }
                | UpdatePhase::Verifying
                | UpdatePhase::Installing
                | UpdatePhase::Restarting
        )
    }
    /// Installing or reopening: the exe on disk is mid-swap, so
    /// closing and every mutating action wait.
    fn installing(&self) -> bool {
        matches!(self, UpdatePhase::Installing | UpdatePhase::Restarting)
    }
    fn label(&self, version: Option<&str>) -> String {
        match self {
            UpdatePhase::Idle => format!("You are on version {APP_VERSION}."),
            UpdatePhase::Checking => "Checking GitHub...".into(),
            UpdatePhase::Available => format!(
                "{} is available \u{b7} you have {APP_VERSION}.",
                version.unwrap_or("An update")
            ),
            UpdatePhase::Downloading { done, total } => {
                if *total > 0 {
                    format!(
                        "Downloading {} \u{b7} {:.1} of {:.1} MB ({:.0}%)",
                        version.unwrap_or("update"),
                        *done as f64 / 1_048_576.0,
                        *total as f64 / 1_048_576.0,
                        (*done as f64 / *total as f64 * 100.0).clamp(0.0, 100.0)
                    )
                } else {
                    format!(
                        "Downloading {} \u{b7} {:.1} MB",
                        version.unwrap_or("update"),
                        *done as f64 / 1_048_576.0
                    )
                }
            }
            UpdatePhase::Verifying => "Verifying the download (SHA-256)...".into(),
            UpdatePhase::Installing => "Installing...".into(),
            UpdatePhase::Restarting => "Installed. Reopening the updated app...".into(),
            UpdatePhase::UpToDate => format!("You are on the latest version ({APP_VERSION})."),
            // No blanket "nothing was changed": a reopen or marker
            // failure happens after the install landed, and the
            // error text itself says what state things are in.
            UpdatePhase::Failed(e) => format!("Update failed: {e}."),
        }
    }
}

/// One rendered Live log row: a collapsible section header, or a line.
/// Live log geometry: elapsed column, level chip, header and line
/// heights. One source, so height math and painting cannot drift.
const LOG_TIME_W: f32 = 56.0;
const LOG_CHIP_W: f32 = 44.0;
const LOG_HEADER_H: f32 = 28.0;

#[derive(Clone, Copy, PartialEq)]
enum LogRow {
    Header(usize),
    Line(usize),
}

/// Cached Live log view model. Keyed by the log sequence counter
/// (not length: at the 2000-line cap the length stops changing while
/// lines drain and arrive, which used to serve stale rows), the
/// filter, the level filter, the expanded-section set and the width
/// the row heights were measured for. Rebuilt only when one changes,
/// never per animation frame.
struct LogRowsCache {
    seq: u64,
    filter: String,
    level: Option<LogLevel>,
    expanded_hash: u64,
    width_key: i32,
    rows: Vec<LogRow>,
    sections: Vec<LogSection>,
    counts: [usize; 4],
    /// Prefix sums of row heights, len = rows + 1, for viewport
    /// virtualization: only rows on screen are ever laid out.
    offsets: Vec<f32>,
}

/// A cached reading is fresh only inside its TTL; no reading at all
/// is never fresh. One rule for the per-app GPU status cache, so a
/// frame can never re-enumerate processes or re-read the registry
/// just because the window repainted.
fn cache_fresh(age: Option<Duration>, ttl: Duration) -> bool {
    age.map(|a| a < ttl).unwrap_or(false)
}

/// Log level for one verify readback line, from the same row
/// classification the verified-values table paints: a mismatch,
/// unreadable-after-write, MISSING or bare failure line is an
/// error, never Info; a skipped-but-unreadable row warns; a match
/// is Ok; other skipped rows stay Info.
fn verify_log_level(line: &str) -> LogLevel {
    let owned = [line.to_string()];
    match verify_rows(&owned).first().and_then(|r| r.ok) {
        Some(true) => LogLevel::Ok,
        Some(false) if line.contains("skipped") => LogLevel::Warn,
        Some(false) => LogLevel::Error,
        None => LogLevel::Info,
    }
}

/// Log level for one drift-check line: every drift finding warns,
/// including the "Drift found:" summary and an unreadable active
/// plan (both used to log Info under a warning toast); a clean
/// check is Ok; skipped/context lines stay Info.
fn drift_log_level(line: &str) -> LogLevel {
    if line.starts_with("Drift:")
        || line.starts_with("Drift found:")
        || line == "Active plan unreadable."
    {
        LogLevel::Warn
    } else if line.starts_with("No drift") {
        LogLevel::Ok
    } else {
        LogLevel::Info
    }
}

fn drift_bad_count(lines: &[String]) -> usize {
    lines.iter().filter(|l| l.starts_with("Drift:")).count()
}

/// Tone of the current Verified claim, shared by the header chip
/// and the Diagnostics chip so neither can stay green after the
/// state it claims has moved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClaimTone {
    Success,
    Warning,
    Danger,
    Dim,
}

/// The Verified claim as it stands now, not as the apply left it:
/// a rollback (or a failed one) and found drift both retire the
/// green claim, a partial verify warns, and no verify yet is dim,
/// never green.
fn verified_claim(report: Option<&Report>, drift_bad: usize) -> (String, ClaimTone) {
    let Some(r) = report.filter(|r| r.verify_checked > 0) else {
        return ("Not verified yet".into(), ClaimTone::Dim);
    };
    let base = format!("Verified {}/{}", r.verify_ok, r.verify_checked);
    if r.rollback_error.is_some() {
        (format!("{base} \u{b7} rollback failed"), ClaimTone::Danger)
    } else if r.rolled_back {
        (format!("{base} \u{b7} rolled back"), ClaimTone::Danger)
    } else if drift_bad > 0 {
        (
            format!("{base} \u{b7} {drift_bad} drift"),
            ClaimTone::Warning,
        )
    } else if r.verify_ok == r.verify_checked {
        (base, ClaimTone::Success)
    } else {
        (base, ClaimTone::Warning)
    }
}

fn claim_color(p: &Palette, tone: ClaimTone) -> egui::Color32 {
    match tone {
        ClaimTone::Success => p.success,
        ClaimTone::Warning => p.warning,
        ClaimTone::Danger => p.danger,
        ClaimTone::Dim => p.dim,
    }
}

/// Launch/Restart proceed when the GPU preference write landed, or
/// when GPU policies are off and nothing was meant to be written:
/// turning the policy off must not block starting the app. A real
/// write failure still blocks, so the app never launches onto the
/// wrong GPU under a success toast.
fn launch_after_gpu_apply(policies_on: bool, apply_ok: bool) -> bool {
    !policies_on || apply_ok
}

/// An update is confirmed only once a whole frame has completed:
/// confirming at the start of the first update() would clear the
/// rollback marker before anything was presented, so a first frame
/// that hangs or panics mid-render would still count as working.
/// The second frame's start is the first proof frame one landed.
fn update_confirm_due(frames_completed: u8, already_confirmed: bool) -> bool {
    !already_confirmed && frames_completed >= 1
}

/// At-a-glance rows from the config as it stands when the card
/// renders. Built at render time, after the cards that edit these
/// fields have run in the same frame, so a slider or segmented
/// change shows in the glance at once: no repaint-every-frame
/// while settings are dirty, and no first-edit lag.
fn glance_rows(cfg: &Config) -> Vec<(&'static str, String)> {
    // Five rows on one label/value grid. Values wrap whole:
    // nothing elides, so the glance never hides a number.
    vec![
        (
            "Maximum",
            format!(
                "{}% plugged in \u{b7} {}% battery \u{b7} {}",
                cfg.maximum_brightness,
                cfg.maximum_brightness_battery,
                if cfg.maximum_refresh_hz == 0 {
                    "display max".to_string()
                } else {
                    format!("{} Hz", cfg.maximum_refresh_hz)
                }
            ),
        ),
        (
            "Efficient",
            format!(
                "{}% plugged in \u{b7} {}% battery \u{b7} {}",
                cfg.efficient_brightness_plugged,
                cfg.efficient_brightness,
                if cfg.efficient_refresh_hz == 0 {
                    "smart refresh".to_string()
                } else {
                    format!("{} Hz", cfg.efficient_refresh_hz)
                }
            ),
        ),
        (
            "Timers",
            format!(
                "Maximum sleep {}/{} \u{b7} screen {}/{} \u{b7} Efficient sleep {}/{} \u{b7} screen {}/{} min (plugged in/battery)",
                cfg.maximum_standby_minutes,
                cfg.maximum_standby_battery_minutes,
                cfg.maximum_monitor_minutes,
                cfg.maximum_monitor_battery_minutes,
                cfg.efficient_standby_plugged_minutes,
                cfg.efficient_standby_minutes,
                cfg.efficient_monitor_plugged_minutes,
                cfg.efficient_monitor_minutes
            ),
        ),
        (
            "Battery",
            format!(
                "Energy Saver {}% Efficient \u{b7} {}% Maximum guard \u{b7} warning {}% \u{b7} idle dim {}%",
                cfg.efficient_energy_saver_percent,
                cfg.maximum_energy_saver_percent,
                cfg.low_battery_warning_percent,
                cfg.efficient_dimmed_brightness_percent
            ),
        ),
        (
            "Browser",
            format!(
                "GPU {} \u{b7} saver {} \u{b7} {}",
                ["Smart", "Discrete", "Integrated"]
                    [cfg.browser_gpu_preference.min(2) as usize],
                ["Moderate", "Balanced", "Maximum"]
                    [cfg.efficient_memory_saver_level.min(2) as usize],
                fan_boost_label()
            ),
        ),
    ]
}

struct App {
    ctx: egui::Context,
    hw: Option<Hardware>,
    detecting: bool,
    first_detect_done: bool,
    /// True on the very first launch (no config file existed yet): the scan
    /// view opens as soon as the first detection lands.
    first_run: bool,
    /// The user asked to see the three-step guide again from About:
    /// session-only, never persisted, cleared by Hide guide and by a
    /// verified apply.
    guide_reshown: bool,
    /// A mode card was clicked this session: step two is done, so
    /// step three (Apply) is the current one. Session-only, never
    /// persisted — a fresh launch starts the guide at step two again
    /// until a card is picked.
    target_picked: bool,
    current: CurrentMode,
    cfg: Config,
    saved_cfg: Config,
    tab: Tab,
    log: Vec<LogLine>,
    progress: f32,
    progress_label: String,
    last_logged_progress: String,
    busy: bool,
    busy_since: Option<Instant>,
    last_report: Option<Report>,
    drift: Vec<String>,
    target: Mode,
    theme_kind: ThemeKind,
    /// System / Dark / Light as picked; theme_kind is what it resolves
    /// to right now.
    theme_pref: ThemePreference,
    /// Dashboard live update speed as picked; applies at once.
    live_speed: LiveUpdateSpeed,
    /// Windows Animation effects off: switches snap, the graph steps
    /// per reading instead of scrolling. Re-read at most every 5 s
    /// on frames that happen anyway, never by arming a wake-up.
    reduced_motion: bool,
    last_motion_check: Option<Instant>,
    /// Last Windows app-mode check while following System, so the
    /// registry is read at most every few seconds, never per frame.
    last_theme_check: Option<Instant>,
    pal: Palette,
    /// Native window handle, for title-bar theming. 0 when unavailable.
    hwnd: isize,
    state: platform::AppState,
    modal: Modal,
    toast: Option<Toast>,
    log_filter: String,
    /// Ctrl+F asked for the filter box: focus it (and select any term
    /// already there) on the next Live log frame, then clear this.
    focus_log_filter: bool,
    log_level_filter: Option<LogLevel>,
    log_follow: bool,
    /// Next log line identity; also the cache invalidation key.
    log_seq: u64,
    /// Sections whose open/closed state the user flipped from the
    /// group default, keyed by first-line seq.
    log_toggled: std::collections::HashSet<u64>,
    /// Diagnostics healthy-checks summary expanded.
    diag_healthy_open: bool,
    diag_report_open: bool,
    diag_cache: String,
    diag_dirty: bool,
    /// Cached self-diagnosis (recomputed at most every 2 s or when the
    /// diagnostic inputs change; never per animation frame).
    problems_cache: Option<(Instant, Vec<Problem>)>,
    /// Cached settings warnings keyed by the exact config (with the
    /// list texts folded in) they were computed from.
    /// Key includes has_discrete: the same config warns
    /// differently once the scan lands, and a config-only key
    /// served the pre-scan warnings forever.
    warnings_cache: Option<(Config, bool, Vec<String>)>,
    /// Cached log filter rows + level counts, keyed by log length,
    /// filter text and level filter.
    log_rows_cache: Option<LogRowsCache>,
    already_running: bool,
    close_confirmed: bool,
    useful_text: String,
    junk_text: String,
    gpu_text: String,
    /// Extracted exe icons for added GPU apps, keyed by path.
    /// None = no icon in the exe; placeholder shows instead.
    gpu_app_icons: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    /// Cached per-app adapter verdicts (path, verdict), refreshed
    /// in the background at most every 10 s while Settings shows.
    gpu_verdicts: Vec<(String, AppGpuVerdict)>,
    gpu_verdict_at: Option<Instant>,
    gpu_verdict_rx: Option<Receiver<Vec<(String, AppGpuVerdict)>>>,
    gpu_verdict_started: Option<Instant>,
    /// Per-app GPU status (exists, running, Windows readback),
    /// refreshed at most every 2 s per app: app_running enumerates
    /// every process, so reading it, the registry readback and
    /// is_file on every Settings frame was the app's biggest CPU
    /// cost while the page was open.
    gpu_app_status: std::collections::HashMap<String, (Instant, bool, bool, Option<u32>)>,
    /// Path of the app the Restart confirm dialog is about.
    restart_target: Option<String>,
    /// Result of a background app restart, for the toast.
    notice_rx: Option<Receiver<(String, bool)>>,
    rx: Option<Receiver<Msg>>,
    /// Kind of worker that owns `rx`, for panic/disconnect recovery.
    worker_job: Option<WorkerJob>,
    /// Latest live sensor snapshot (real values only, fields may be empty).
    sensors: Sensors,
    sensor_rx: Option<Receiver<Sensors>>,
    sensor_inflight: bool,
    /// A real sensor sample has landed at least once. Before that,
    /// diagnostics must not invent counter warnings from defaults.
    sensors_ever_polled: bool,
    sensor_started: Option<Instant>,
    last_sensor_poll: Option<Instant>,
    /// Consecutive sensor timeouts + earliest respawn: a hung
    /// driver must not accumulate abandoned threads every 10 s.
    sensor_timeouts: u32,
    sensor_retry_after: Option<Instant>,
    /// Modal that already received its initial focus.
    modal_focused: Option<Modal>,
    /// Tab press consumed for the modal this frame: Some(shift).
    modal_tab: Option<bool>,
    /// Busy job description and whether its long-running warning fired.
    busy_job: &'static str,
    busy_warned: bool,
    started: Instant,
    discharge_samples: SampleBuffer,
    cpu_load_samples: SampleBuffer,
    /// Stable graph axes (expand fast, shrink slow: no axis bounce).
    graph_scale_cpu: StableScale,
    graph_scale_discharge: StableScale,
    graph_last_frame: Option<Instant>,
    /// App-clock time the in-flight sensor sample was spawned, so the
    /// sample is stamped when it was measured, not when it landed.
    sensor_sample_t: f64,
    /// Cached verified-table rows: parsing report lines every animation
    /// frame was pure waste. Keyed by a hash of report + drift text.
    verify_cache: Option<(u64, Vec<VerifyRow>, Vec<VerifyRow>, usize)>,
    /// Cached diagnostic-preview row offsets, keyed by a hash of
    /// the report text and the measured width. Exact wrapped
    /// heights, measured once per report/width, never per frame.
    diag_preview_cache: Option<(u64, i32, Vec<f32>)>,
    /// Cached backup existence (filesystem check at most every 2 s,
    /// never per animation frame).
    has_backup_cache: Option<(Instant, bool)>,
    verify_expanded: bool,
    /// Debug demo seed active: sensor polling must not overwrite it.
    /// Only the debug-only seed sets this; release builds never do.
    demo_seed: bool,
    update_phase: UpdatePhase,
    update_release: Option<update::Release>,
    /// Parsed release notes, cached with the release so the About
    /// card never re-parses markdown per frame.
    update_notes: Vec<update::NoteBlock>,
    update_rx: Option<Receiver<Result<update::Release, String>>>,
    update_manual: bool,
    /// This release was found by a manual check: banner shows even
    /// when automatic checks are off, because the user just asked.
    update_found_manually: bool,
    update_install_rx: Option<Receiver<Result<std::path::PathBuf, String>>>,
    update_progress_rx: Option<Receiver<update::UpdateProgress>>,
    /// Installed exe waiting to be reopened (spawn failed once:
    /// retry reopens, never re-downloads).
    update_ready_exe: Option<std::path::PathBuf>,
    /// First presented frame after an update confirms the new
    /// version works (see update_confirm_due).
    update_confirmed: bool,
    /// Whole update() frames completed, capped at 2: the update
    /// confirmation waits for the second frame to start.
    frames_completed: u8,
    /// App logo texture (the shipped icon, embedded as raw RGBA).
    logo: egui::TextureHandle,
    /// Debug harness only: frames rendered and sensor samples landed, so a
    /// headless run can prove the dashboard updates with zero input.
    #[cfg(debug_assertions)]
    frame_count: u64,
    #[cfg(debug_assertions)]
    sample_count: u64,
}

fn list_to_text(list: &[String]) -> String {
    list.join("\n")
}

fn text_to_list(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Same answer as `text_to_list(text) == saved`, without building the
/// list: the unsaved-settings check runs every frame (sidebar dot,
/// save bar, close guard), and rebuilding three app lists with a
/// String per line each time was pure allocation churn at idle.
/// Trimmed non-empty lines must match the saved entries in order.
fn text_list_matches(text: &str, saved: &[String]) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    saved
        .iter()
        .all(|entry| lines.next() == Some(entry.as_str()))
        && lines.next().is_none()
}

impl App {
    fn new(ctx: egui::Context, already_running: bool, hwnd: isize) -> Self {
        // The already-running copy shows a minimal window only: it
        // must not load/heal/write config or state under the first
        // instance (last writer won against its saves).
        let (state, state_notes) = if already_running {
            (platform::AppState::default(), Vec::new())
        } else {
            platform::load_state()
        };
        let theme_pref = ThemePreference::from_label(&state.theme);
        let live_speed = LiveUpdateSpeed::from_label(&state.live_update_speed);
        let theme_kind = theme_pref.resolve(platform::system_apps_use_light_theme());
        let reduced_motion = reduced_motion(platform::system_animations_enabled());
        let pal = theme::palette(theme_kind);
        theme::apply_visuals(&ctx, &pal, reduced_motion);
        let first_run = !state.scan_seen && !already_running;
        let logo = ctx.load_texture(
            "aethermode-logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [128, 128],
                include_bytes!("../assets/icon-128.rgba"),
            ),
            egui::TextureOptions::LINEAR,
        );
        let (cfg, notes) = if already_running {
            (Config::default(), Vec::new())
        } else {
            platform::load_config()
        };
        let mut app = App {
            ctx,
            hw: None,
            detecting: false,
            first_detect_done: false,
            first_run,
            guide_reshown: false,
            target_picked: false,
            current: CurrentMode::Unknown,
            saved_cfg: cfg.clone(),
            useful_text: list_to_text(&cfg.useful_startup_apps),
            junk_text: list_to_text(&cfg.junk_startup_apps),
            gpu_text: list_to_text(&cfg.high_performance_gpu_apps),
            gpu_app_icons: std::collections::HashMap::new(),
            gpu_verdicts: Vec::new(),
            gpu_verdict_at: None,
            gpu_verdict_rx: None,
            gpu_verdict_started: None,
            gpu_app_status: std::collections::HashMap::new(),
            restart_target: None,
            notice_rx: None,
            cfg,
            tab: if first_run {
                Tab::Scan
            } else {
                Tab::from_label(&state.tab)
            },
            log: Vec::new(),
            progress: 0.0,
            progress_label: "Ready".into(),
            last_logged_progress: String::new(),
            busy: false,
            busy_since: None,
            last_report: None,
            drift: Vec::new(),
            target: Mode::Maximum,
            theme_kind,
            theme_pref,
            live_speed,
            reduced_motion,
            last_motion_check: None,
            last_theme_check: None,
            pal,
            hwnd,
            state,
            modal: Modal::None,
            toast: None,
            log_filter: String::new(),
            focus_log_filter: false,
            log_level_filter: None,
            log_follow: true,
            log_seq: 0,
            log_toggled: std::collections::HashSet::new(),
            diag_healthy_open: false,
            diag_report_open: true,
            diag_cache: String::new(),
            diag_dirty: true,
            problems_cache: None,
            warnings_cache: None,
            log_rows_cache: None,
            already_running,
            close_confirmed: false,
            rx: None,
            worker_job: None,
            sensors: Sensors::default(),
            sensor_rx: None,
            sensor_inflight: false,
            sensors_ever_polled: false,
            sensor_started: None,
            last_sensor_poll: None,
            sensor_timeouts: 0,
            sensor_retry_after: None,
            modal_focused: None,
            modal_tab: None,
            busy_job: "",
            busy_warned: false,
            started: Instant::now(),
            discharge_samples: SampleBuffer::new(240),
            cpu_load_samples: SampleBuffer::new(240),
            graph_scale_cpu: StableScale::capped(30.0, 100.0),
            graph_scale_discharge: StableScale::new(15.0),
            graph_last_frame: None,
            sensor_sample_t: 0.0,
            verify_cache: None,
            diag_preview_cache: None,
            has_backup_cache: None,
            verify_expanded: false,
            demo_seed: false,
            update_phase: UpdatePhase::Idle,
            update_release: None,
            update_notes: Vec::new(),
            update_rx: None,
            update_manual: false,
            update_found_manually: false,
            update_install_rx: None,
            update_progress_rx: None,
            update_ready_exe: None,
            update_confirmed: false,
            frames_completed: 0,
            logo,
            #[cfg(debug_assertions)]
            frame_count: 0,
            #[cfg(debug_assertions)]
            sample_count: 0,
        };
        // .old cleanup waits for the first rendered frame
        // (confirm_update_started): until then it is the rollback.
        app.push_log(format!("{APP_NAME} {APP_VERSION} started."), LogLevel::Info);
        if app.reduced_motion {
            app.push_log(
                "Windows animation effects are off: switches snap and the graph steps per reading instead of scrolling.".into(),
                LogLevel::Info,
            );
        }
        app.push_log(
            "Standalone: no external app or tool is used.".into(),
            LogLevel::Info,
        );
        if platform::using_fallback_home() {
            app.push_log(
                format!(
                    "Folder beside the exe is not writable: config and backups live in {}.",
                    platform::config_path()
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                ),
                LogLevel::Warn,
            );
        }
        for note in state_notes.into_iter().chain(notes) {
            app.push_log(note, LogLevel::Warn);
        }
        // Debug-only demo seed for UI proof renders. Compiled out of
        // release builds entirely; the shipped exe can never show it.
        #[cfg(debug_assertions)]
        if matches!(
            std::env::var("AETHERMODE_DEMO").as_deref(),
            Ok("1") | Ok("desktop")
        ) {
            let desktop = std::env::var("AETHERMODE_DEMO").as_deref() == Ok("desktop");
            app.seed_demo(desktop);
            return app;
        }
        if !already_running {
            app.detect_async();
            if app.cfg.check_updates {
                app.check_updates(false);
            }
        }
        app
    }

    #[cfg(debug_assertions)]
    fn seed_demo(&mut self, desktop: bool) {
        self.demo_seed = true;
        self.first_run = false;
        self.tab = Tab::from_label(
            &std::env::var("AETHERMODE_DEMO_TAB").unwrap_or_else(|_| "dashboard".into()),
        );
        if let Ok(theme) = std::env::var("AETHERMODE_DEMO_THEME") {
            self.theme_pref = ThemePreference::from_label(&theme);
            self.theme_kind = self
                .theme_pref
                .resolve(platform::system_apps_use_light_theme());
            self.pal = theme::palette(self.theme_kind);
            theme::apply_visuals(&self.ctx, &self.pal, self.reduced_motion);
        }
        self.first_detect_done = true;
        self.current = CurrentMode::Maximum;
        self.target = Mode::Maximum;
        // Proof render of the F1 shortcut list on request.
        if std::env::var("AETHERMODE_DEMO_SHORTCUTS").as_deref() == Ok("1") {
            self.modal = Modal::Shortcuts;
        }
        // Proof render of the close-with-unsaved dialog on request.
        if std::env::var("AETHERMODE_DEMO_CLOSE_UNSAVED").as_deref() == Ok("1") {
            self.cfg.maximum_brightness = if self.cfg.maximum_brightness == 100 {
                95
            } else {
                100
            };
            self.modal = Modal::CloseUnsaved;
        }
        // Proof render of the update banner / About card on request:
        // notes in the real release format with real-length bullets,
        // phase selectable. Long bullets are the point: short demo
        // notes hid the bullet overflow that shipped in 0.3.2.
        if std::env::var("AETHERMODE_DEMO_UPDATE").as_deref() == Ok("1") {
            let notes = "## What's different since 0.3.2\n\n### Fixed\n\n- **Release notes wrap** \u{2014} update notes in About wrap inside their box at every window width, bullets hang under their text, the first line is never half-cut, and long words break instead of painting past the card edge.\n- **Settings warnings wrap** \u{2014} a long warning in Settings, the vendor notice on the Dashboard and the guide sentence all wrap inside their own column instead of running under the next control or past the card.\n- **Log and diagnostics rows** \u{2014} wrapped lines are measured with the real font at the exact painted width, rows end before the scrollbar gutter, and a long section summary elides instead of painting over its counts.\n- **Tile values stay inside** \u{2014} a long hardware or gauge value shrinks, then elides at the floor size, and a long tile detail grows its row instead of being cut at two lines.\n";
            self.update_notes = update::parse_notes(notes);
            self.update_release = Some(update::Release {
                version: "0.3.3".into(),
                notes: notes.into(),
                html_url: update::RELEASES_PAGE.into(),
                asset: Some(update::ReleaseAsset {
                    name: "AetherMode.exe".into(),
                    url: "https://github.com/iK4w4/AetherMode/releases".into(),
                    size: 7_200_000,
                    sha256: None,
                }),
            });
            self.update_phase = match std::env::var("AETHERMODE_DEMO_UPDATE_PHASE").as_deref() {
                Ok("downloading") => UpdatePhase::Downloading {
                    done: 4_400_000,
                    total: 7_200_000,
                },
                Ok("failed") => UpdatePhase::Failed("no answer from GitHub (offline?)".into()),
                _ => UpdatePhase::Available,
            };
        }
        // Proof renders of the unsaved dot / save bar on request.
        if std::env::var("AETHERMODE_DEMO_DIRTY").as_deref() == Ok("1") {
            self.cfg.maximum_brightness = if self.cfg.maximum_brightness == 100 {
                95
            } else {
                100
            };
        }
        if desktop {
            // Example desktop: single display GPU, no battery, no vendor
            // sensor. The GPU reads Active with load, never Asleep.
            self.hw = Some(Hardware {
                manufacturer: "Example Systems".into(),
                model: "Desktop X1".into(),
                cpu: "Intel(R) Core(TM) i7-14700".into(),
                logical_processors: 20,
                cpu_cores: Some(12),
                cpu_perf_cores: Some(8),
                cpu_eff_cores: Some(4),
                gpus: vec!["NVIDIA GeForce RTX 4070".into()],
                display_gpus: vec!["NVIDIA GeForce RTX 4070".into()],
                gpu_vram_mb: Some(12288),
                ram_total_gb: 32,
                ram_sticks: 2,
                ram_speed_mhz: 5200,
                ram_type: "DDR5".into(),
                ram_channels: Some(2),
                display_current_hz: 165,
                display_rates_hz: vec![60, 120, 144, 165],
                display_width: 2560,
                display_height: 1440,
                display_mode_count: 24,
                display_hdr: Some(false),
                battery_percent: None,
                on_ac: Some(true),
                os_build: "Windows 11 (build 26100.1)".into(),
                os_edition: "Windows 11 Pro".into(),
                bios_version: "1.20".into(),
                bios_date: "01/01/2026".into(),
                active_plan: "AetherMode Maximum".into(),
                hibernate_enabled: Some(true),
                hiberfile_reduced: Some(false),
                fast_startup_enabled: Some(true),
                modern_standby: Some(false),
                s3_sleep: Some(true),
                power_throttling_off: Some(false),
                gpu_scheduling: Some(true),
                memory_integrity: Some(true),
                secure_boot: Some(true),
                uac_enabled: Some(true),
                uac_never_notify: Some(false),
                delete_notify_policy_disabled: None,
                ntfs_delete_notify_disabled: Some(false),
                firewall_off_profiles: Some(vec![]),
                automatic_updates_disabled: Some(false),
                restart_pending_reasons: Some(vec![]),
                uptime_seconds: Some(2 * 86_400 + 4 * 3_600 + 9 * 60),
                energy_saver_on: None,
                display_count: Some(2),
                remote_desktop_allowed: Some(false),
                commit_used_bytes: Some(25_165_824_000),
                commit_limit_bytes: Some(49_400_000_000),
                commit_peak_bytes: Some(43_100_000_000),
                storage_model: "Example NVMe SSD".into(),
                storage_capacity_gb: Some(1000),
                storage_bus: "NVMe".into(),
                storage_free_bytes: Some(420_000_000_000),
                vendor_software: vec![],
                power_plans: [
                    "Balanced",
                    "High performance",
                    "Power saver",
                    "AetherMode Maximum",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect(),
                discovered_apps: vec![
                    ("Chrome", AppCategory::Browser),
                    ("Brave", AppCategory::Browser),
                    ("Telegram", AppCategory::Chat),
                    ("Steam", AppCategory::Launcher),
                    ("Epic Games Launcher", AppCategory::Launcher),
                    ("Battle.net", AppCategory::Launcher),
                ]
                .into_iter()
                .map(|(name, category)| DiscoveredApp {
                    name: name.into(),
                    path: "demo".into(),
                    category,
                })
                .collect(),
                elevated: true,
                chassis_kind: ChassisKind::Desktop,
                cpu_vendor: CpuVendor::Intel,
                has_battery: false,
                storage: StorageKind::Unknown,
                ..Default::default()
            });
            self.sensors = Sensors {
                cpu_load_percent: Some(5.0),
                gpu_load_percent: Some(72.0),
                gpu_display_percent: Some(9.0),
                gpu_other_percent: Some(72.0),
                ram_used_percent: Some(62.0),
                ram_used_gb: Some(19.9),
                ram_total_gb: Some(32.0),
                on_ac: Some(true),
                ..Default::default()
            };
            for i in 0..120 {
                let t = i as f64 * 0.5;
                self.cpu_load_samples
                    .push(t, 12.0 + (i as f32 * 0.08).sin() * 7.0 + (i as f32 * 0.004));
            }
            let mut verify: Vec<String> = vec![
                "Lid action: skipped on a desktop (no battery or lid to apply it to)".into(),
                "Energy Saver threshold %: skipped on a desktop (no battery or lid to apply it to)"
                    .into(),
                "Energy Saver brightness %: skipped on a desktop (no battery or lid to apply it to)"
                    .into(),
                "Plan brightness %: skipped on a desktop (no battery or lid to apply it to)"
                    .into(),
            ];
            verify.extend((1..=26).map(|i| format!("Power value {i}: AC=100 DC=100 OK")));
            self.last_report = Some(Report {
                mode: "Maximum".into(),
                steps: vec![Step {
                    name: "Apply".into(),
                    ok: true,
                    detail: "demo".into(),
                    summary: false,
                }],
                verify,
                verify_checked: 26,
                verify_ok: 26,
                manual: vec![
                    "Vendor software: performance mode, fan curve Auto, max fan OFF.".into(),
                    "Restart Windows once after switching modes.".into(),
                    "Fans must follow temperature only, never pinned at 100%.".into(),
                ],
                finished_at: "demo".into(),
                backup_path: Some("demo-backup".into()),
                ..Default::default()
            });
        } else {
            self.hw = Some(Hardware {
                manufacturer: "Micro-Star International Co., Ltd.".into(),
                model: "Laptop 15".into(),
                cpu: "13th Gen Intel(R) Core(TM) i7-13700H".into(),
                logical_processors: 20,
                cpu_cores: Some(14),
                cpu_perf_cores: Some(6),
                cpu_eff_cores: Some(8),
                gpus: vec![
                    "Intel(R) Iris(R) Xe Graphics".into(),
                    "NVIDIA GeForce RTX 4070 Laptop GPU".into(),
                ],
                gpu_vram_mb: Some(8192),
                display_gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
                ram_total_gb: 32,
                ram_sticks: 2,
                ram_speed_mhz: 4800,
                ram_type: "DDR5".into(),
                ram_channels: Some(2),
                display_current_hz: 240,
                display_rates_hz: vec![60, 240],
                display_width: 2560,
                display_height: 1440,
                display_mode_count: 8,
                display_hdr: None,
                battery_design_mwh: Some(90000),
                battery_full_mwh: Some(82800),
                battery_cycles: Some(120),
                battery_temperature_tenths_c: Some(315),
                os_edition: "Windows 11 Home".into(),
                bios_version: "1.10".into(),
                bios_date: "01/01/2026".into(),
                active_plan: "AetherMode Maximum".into(),
                hibernate_enabled: Some(true),
                hiberfile_reduced: Some(false),
                fast_startup_enabled: Some(true),
                modern_standby: Some(true),
                s3_sleep: Some(false),
                power_throttling_off: Some(false),
                gpu_scheduling: Some(true),
                memory_integrity: Some(true),
                secure_boot: Some(true),
                uac_enabled: Some(true),
                uac_never_notify: Some(false),
                delete_notify_policy_disabled: None,
                ntfs_delete_notify_disabled: Some(false),
                firewall_off_profiles: Some(vec![]),
                automatic_updates_disabled: Some(false),
                restart_pending_reasons: Some(vec![]),
                uptime_seconds: Some(2 * 86_400 + 4 * 3_600 + 9 * 60),
                energy_saver_on: Some(false),
                display_count: Some(1),
                remote_desktop_allowed: Some(false),
                commit_used_bytes: Some(25_165_824_000),
                commit_limit_bytes: Some(49_400_000_000),
                commit_peak_bytes: Some(43_100_000_000),
                storage_model: "Example NVMe SSD".into(),
                storage_capacity_gb: Some(1000),
                storage_bus: "NVMe".into(),
                storage_free_bytes: Some(420_000_000_000),
                battery_percent: Some(80),
                on_ac: Some(true),
                charge_watts: Some(45.0),
                os_build: "Windows 11 (build 26100.1)".into(),
                vendor_software: vec!["MSI Center".into()],
                power_plans: [
                    "Balanced",
                    "High performance",
                    "Power saver",
                    "AetherMode Maximum",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect(),
                discovered_apps: vec![
                    ("Chrome", AppCategory::Browser),
                    ("Telegram", AppCategory::Chat),
                    ("Steam", AppCategory::Launcher),
                ]
                .into_iter()
                .map(|(name, category)| DiscoveredApp {
                    name: name.into(),
                    path: "demo".into(),
                    category,
                })
                .collect(),
                elevated: true,
                chassis_kind: ChassisKind::Laptop,
                cpu_vendor: CpuVendor::Intel,
                has_battery: true,
                battery_health: Some(92),
                storage: StorageKind::Nvme,
                ..Default::default()
            });
            self.sensors = Sensors {
                battery_percent: Some(80),
                on_ac: Some(true),
                charge_watts: Some(45.0),
                cpu_load_percent: Some(18.0),
                gpu_load_percent: Some(72.0),
                gpu_display_percent: Some(9.0),
                gpu_other_percent: Some(72.0),
                ram_used_percent: Some(44.0),
                ram_used_gb: Some(14.1),
                ram_total_gb: Some(32.0),
                ..Default::default()
            };
            // Proof render of the graph collecting state on request:
            // one seeded sample, so the longer collecting message
            // shows and must wrap inside the plot at narrow widths.
            if std::env::var("AETHERMODE_DEMO_COLLECTING").as_deref() == Ok("1") {
                self.cpu_load_samples.push(59.5, 18.0);
            } else {
                for i in 0..120 {
                    let t = i as f64 * 0.5;
                    self.cpu_load_samples
                        .push(t, 18.0 + (i as f32 * 0.07).sin() * 6.0);
                }
            }
            let verify: Vec<String> = (1..=30)
                .map(|i| format!("Power value {i}: AC=100 DC=100 OK"))
                .collect();
            self.last_report = Some(Report {
                mode: "Maximum".into(),
                steps: vec![Step {
                    name: "Apply".into(),
                    ok: true,
                    detail: "demo".into(),
                    summary: false,
                }],
                verify,
                verify_checked: 30,
                verify_ok: 30,
                manual: vec!["Restart Windows once after switching modes.".into()],
                finished_at: "demo".into(),
                ..Default::default()
            });
        }
        self.started = Instant::now() - Duration::from_secs(60);
        self.progress_label = "Ready".into();
        self.state.last_mode = Some("Maximum".into());
        self.state.last_apply_time = "demo".into();
        // Proof render of the first-apply guide on request: pretend no
        // mode was ever applied and the guide was never hidden.
        if std::env::var("AETHERMODE_DEMO_GUIDE").as_deref() == Ok("1") {
            self.state.last_mode = None;
            self.state.guide_done = false;
        }
        if let Some(report) = &mut self.last_report {
            for i in 1..=152 {
                report.manual.push(format!(
                    "Setting {i}: Why: performance bias only where power is free; never pinned, responsiveness kept on both sources."
                ));
            }
        }
        // Demo GPU apps for the Settings proof render: generic names,
        // one with an icon texture, one placeholder, choices spread.
        self.cfg.gpu_apps = vec![
            GpuApp {
                path: r"C:\Apps\Video Editor\VideoEditor.exe".into(),
                preference: 0,
            },
            GpuApp {
                path: r"C:\Games\Example Game\ExampleGame.exe".into(),
                preference: 1,
            },
        ];
        self.saved_cfg = self.cfg.clone();
        self.gpu_app_icons.insert(
            r"C:\Apps\Video Editor\VideoEditor.exe".into(),
            Some(self.logo.clone()),
        );
        self.gpu_app_icons
            .insert(r"C:\Games\Example Game\ExampleGame.exe".into(), None);
        // Grouped seed mirroring a real apply, so log/diagnostics
        // proof renders show the sections a user actually gets.
        for line in [
            "Laptop: Demo Laptop 15",
            "CPU: Demo i7 (20 logical, hybrid 6 performance + 8 efficiency cores)",
            "GPU: Demo RTX Laptop GPU + Demo UHD Graphics",
            "RAM: 16 GB DDR5, 1 stick(s) @ 4800 MHz, single-channel (firmware)",
            "Display: 1920x1080 @ 240 Hz now, primary display offers 60 Hz, 240 Hz",
            "Battery: 80% / AC",
            "Secure Boot: on as Windows reports it",
            "Windows firewall: on for the domain, private and public profiles",
        ] {
            self.push_log_group(line.into(), LogLevel::Info, LogGroup::Scan);
        }
        for line in [
            "[  3%] Preparing Maximum",
            "[ 10%] Backup saved",
            "[ 18%] Writing power values",
            "[100%] Verified",
            "Maximum applied and verified. Failed steps: 0.",
            "[OK] Backup snapshot - Recovered baseline saved. Rollback returns to 'Balanced'.",
            "[OK] Create plan - AetherMode Maximum rebuilt fresh from Balanced",
            "[OK] Verify - 152 of 152 power values read back correct",
        ] {
            let level = if line.starts_with("[OK]") || line.contains("applied and verified") {
                LogLevel::Ok
            } else {
                LogLevel::Info
            };
            self.push_log_group(line.into(), level, LogGroup::Apply);
        }
        for i in 1..=152 {
            self.push_log_group(
                format!("Setting {i}: AC=100 DC=50 OK"),
                LogLevel::Info,
                LogGroup::Verify,
            );
        }
        for i in 1..=152 {
            self.push_log_group(
                format!("Setting {i}: Why: performance bias only where power is free; never pinned, responsiveness kept on both sources."),
                LogLevel::Info,
                LogGroup::Why,
            );
        }
        for line in [
            "Vendor profile is a manual step: set Extreme Performance, fan boost OFF.",
            "Restart Windows once after switching modes. Some values need it.",
            "Fans must follow temperature only, on their automatic curve, never fan boost.",
        ] {
            self.push_log_group(line.into(), LogLevel::Info, LogGroup::Manual);
        }
    }

    fn push_log(&mut self, text: String, level: LogLevel) {
        self.push_log_group(text, level, LogGroup::Session);
    }

    fn push_log_group(&mut self, text: String, level: LogLevel, group: LogGroup) {
        let mut line = LogLine::grouped(text, level, group);
        line.at_secs = self.started.elapsed().as_secs();
        line.seq = self.log_seq;
        self.log_seq += 1;
        self.log.push(line);
        if self.log.len() > 2000 {
            let excess = self.log.len() - 2000;
            self.log.drain(..excess);
            // Toggled-section seqs for pruned lines would otherwise
            // accumulate for the whole session.
            let first_seq = self.log.first().map(|l| l.seq).unwrap_or(self.log_seq);
            self.log_toggled.retain(|seq| *seq >= first_seq);
        }
        self.diag_dirty = true;
    }

    fn toast(&mut self, text: String, ok: bool) {
        self.toast = Some(Toast {
            text,
            ok,
            until: Instant::now() + Duration::from_secs(4),
        });
    }

    /// Run a job on a worker thread. Panics are caught and reported, the
    /// channel always gets a terminal message, and the UI is repainted on
    /// every send so progress never waits for the next input event.
    fn spawn<F>(&mut self, kind: WorkerJob, job: F)
    where
        F: FnOnce(Sender<Msg>, egui::Context) + Send + 'static,
    {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.worker_job = Some(kind);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let tx_panic = tx.clone();
            let ctx_panic = ctx.clone();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(tx, ctx)));
            if result.is_err() {
                let _ = tx_panic.send(Msg::Panicked(kind.panic_message().into()));
                ctx_panic.request_repaint();
            }
        });
    }

    /// Manual Re-scan (button or F5/Ctrl+R): the user's explicit
    /// retry, so it also resets the hung-sensor-poll cap. Auto
    /// re-detects after apply/rollback/panic must not: they would
    /// silently re-arm sensor polling into a hung driver the cap
    /// had already stopped, leaking abandoned threads again.
    fn rescan_async(&mut self) {
        if self.detecting || self.busy {
            return;
        }
        self.sensor_timeouts = 0;
        self.sensor_retry_after = None;
        self.detect_async();
    }

    fn detect_async(&mut self) {
        if self.detecting || self.busy {
            return;
        }
        self.detecting = true;
        let cfg = self.cfg.clone();
        self.spawn(WorkerJob::Detect, move |tx, ctx| {
            let hw = platform::detect_with_config(&cfg);
            let current = platform::current_mode(&cfg, hw.machine_kind());
            let _ = tx.send(Msg::Detected(Box::new(hw), current));
            ctx.request_repaint();
        });
    }

    /// Live-sensor poll for the dashboard: battery driver, CPU load, RAM,
    /// desktop GPU counters where awake, vendor status where it
    /// exists. Runs on a worker thread; the sample landing requests a
    /// repaint, and every frame arms the next wake-up for the remaining
    /// cadence, so gauges and graph advance with zero mouse input. (The
    /// old code only armed a wake-up when spawning: a sample landing
    /// before the next poll was due left nothing scheduled, and the
    /// dashboard froze until the mouse moved.)
    fn has_backup(&mut self) -> bool {
        if let Some((at, value)) = self.has_backup_cache {
            if at.elapsed() < Duration::from_secs(2) {
                return value;
            }
        }
        let value = platform::has_backup();
        self.has_backup_cache = Some((Instant::now(), value));
        value
    }

    fn poll_sensors(&mut self, ctx: &egui::Context) {
        // Demo seed is static for screenshots, unless the debug harness
        // explicitly asks for live samples over the demo machine.
        #[cfg(debug_assertions)]
        let demo_live = std::env::var("AETHERMODE_DEMO_LIVE").as_deref() == Ok("1");
        #[cfg(not(debug_assertions))]
        let demo_live = false;
        if self.demo_seed && !demo_live {
            return;
        }
        if let Some(rx) = &self.sensor_rx {
            match rx.try_recv() {
                Ok(sensors) => {
                    self.sensor_inflight = false;
                    self.sensor_started = None;
                    self.sensor_timeouts = 0;
                    self.sensor_retry_after = None;
                    #[cfg(debug_assertions)]
                    {
                        self.sample_count += 1;
                    }
                    let t = self.sensor_sample_t;
                    if let Some(w) = sensors.discharge_watts {
                        self.discharge_samples.push(t, w);
                    }
                    if let Some(l) = sensors.cpu_load_percent {
                        self.cpu_load_samples.push(t, l);
                    }
                    self.sensors = sensors;
                    self.sensors_ever_polled = true;
                    let sensors = &self.sensors;
                    // Keep the header/dashboard battery facts fresh too.
                    if let Some(hw) = &mut self.hw {
                        // Unconditional: an unknown reading replaces
                        // the old one instead of leaving a stale
                        // percent presented as current.
                        hw.battery_percent = sensors.battery_percent;
                        hw.on_ac = sensors.on_ac;
                        hw.discharge_watts = sensors.discharge_watts;
                        hw.charge_watts = sensors.charge_watts;
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.sensor_inflight = false;
                    self.sensor_started = None;
                    self.sensor_rx = None;
                }
                Err(TryRecvError::Empty) => {
                    // Worker timeout: abandon a hung poll so the chain
                    // restarts. The old worker's send simply fails.
                    if self
                        .sensor_started
                        .map(|t| t.elapsed() > Duration::from_secs(10))
                        .unwrap_or(false)
                    {
                        self.sensor_inflight = false;
                        self.sensor_started = None;
                        self.sensor_rx = None;
                        self.sensor_timeouts = self.sensor_timeouts.saturating_add(1);
                        if sensor_retry_allowed(self.sensor_timeouts) {
                            let backoff = sensor_timeout_backoff(self.sensor_timeouts);
                            self.sensor_retry_after = Some(Instant::now() + backoff);
                            self.push_log(
                                format!(
                                    "Sensor poll timed out; retrying in {} s.",
                                    backoff.as_secs()
                                ),
                                LogLevel::Warn,
                            );
                        } else {
                            // Stop spawning workers into a hung driver:
                            // each abandoned thread may never return.
                            self.push_log(
                                "Sensor polls keep timing out, so live polling stopped. Press Re-scan to try again.".into(),
                                LogLevel::Warn,
                            );
                        }
                    }
                }
            }
        }
        // Only the dashboard shows live gauges; other pages pause the poll
        // (returning re-arms it immediately because the last poll is old).
        // While busy applying, progress repaints already drive frames.
        // Minimized: egui cannot paint anyway; do not arm wake-ups or
        // spawn sensor work until the window returns.
        let (focused, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.focused.unwrap_or(true), v.minimized.unwrap_or(false))
        });
        if self.tab != Tab::Dashboard || self.hw.is_none() || self.busy || minimized {
            return;
        }
        // Paused takes no readings and arms no wake-ups: the frozen
        // dashboard costs nothing until the user picks a speed again.
        let Some(cadence) = self.live_speed.cadence() else {
            return;
        };
        let age = self.last_sensor_poll.map(|t| t.elapsed());
        let retry_blocked = !sensor_retry_allowed(self.sensor_timeouts)
            || self
                .sensor_retry_after
                .map(|at| Instant::now() < at)
                .unwrap_or(false);
        if !retry_blocked && poll_due(age, cadence, self.sensor_inflight) {
            self.sensor_inflight = true;
            self.sensor_started = Some(Instant::now());
            self.last_sensor_poll = Some(Instant::now());
            self.sensor_sample_t = self.started.elapsed().as_secs_f64();
            let (tx, rx) = channel();
            self.sensor_rx = Some(rx);
            // Precompute the one fact the worker needs; cloning the
            // whole Hardware record every poll was pure allocation.
            let gpu_poll = self
                .hw
                .as_ref()
                .map(|h| gpu_load_poll_allowed(h.machine_kind(), &h.gpus, &h.display_gpus))
                .unwrap_or(false);
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let sensors = platform::read_sensors(gpu_poll);
                let _ = tx.send(sensors);
                // The landing sample must paint even if the user never
                // touches the mouse.
                ctx2.request_repaint();
            });
        }
        // Render cadence is separate from sample cadence: repaint at
        // animation rate so the fixed graph window scrolls smoothly
        // between samples and gauges never wait for the mouse. This
        // only runs while the dashboard is visible (guard above), so
        // other pages and a hidden window burn nothing.
        let age = self.last_sensor_poll.map(|t| t.elapsed());
        let delay = next_poll_delay(age, cadence, self.sensor_inflight);
        let frame = dashboard_frame_interval(focused, self.reduced_motion, cadence);
        ctx.request_repaint_after(delay.min(frame));
    }

    fn fan_label(&self) -> String {
        fan_boost_label()
    }

    fn sync_cfg_from_texts(&mut self) {
        self.cfg.useful_startup_apps = text_to_list(&self.useful_text);
        self.cfg.junk_startup_apps = text_to_list(&self.junk_text);
        self.cfg.high_performance_gpu_apps = text_to_list(&self.gpu_text);
    }

    fn reload_settings_from_file(&mut self) {
        if self.update_phase.busy() {
            return;
        }
        let (cfg, notes) = platform::load_config();
        self.cfg = cfg;
        self.saved_cfg = self.cfg.clone();
        self.useful_text = list_to_text(&self.cfg.useful_startup_apps);
        self.junk_text = list_to_text(&self.cfg.junk_startup_apps);
        self.gpu_text = list_to_text(&self.cfg.high_performance_gpu_apps);
        self.diag_dirty = true;
        for note in notes {
            self.push_log(note, LogLevel::Warn);
        }
        self.toast("Settings reloaded from file.".into(), true);
    }

    fn settings_dirty(&self) -> bool {
        // Whole-config compare: a hand-listed field set silently missed
        // the Maximum timers, Energy Saver level and update switch, so
        // changing only one of those never showed the save bar.
        self.cfg != self.saved_cfg
            || !text_list_matches(&self.useful_text, &self.saved_cfg.useful_startup_apps)
            || !text_list_matches(&self.junk_text, &self.saved_cfg.junk_startup_apps)
            || !text_list_matches(&self.gpu_text, &self.saved_cfg.high_performance_gpu_apps)
    }

    /// Validate + persist settings. Returns corrections made.
    fn save_settings(&mut self) -> Result<Vec<String>, String> {
        self.sync_cfg_from_texts();
        let corrections = self.cfg.validate();
        // Reflect validated lists back into the editors.
        self.useful_text = list_to_text(&self.cfg.useful_startup_apps);
        self.junk_text = list_to_text(&self.cfg.junk_startup_apps);
        self.gpu_text = list_to_text(&self.cfg.high_performance_gpu_apps);
        platform::save_config(&self.cfg)?;
        self.saved_cfg = self.cfg.clone();
        Ok(corrections)
    }

    fn save_settings_if_dirty(&mut self) -> Result<Vec<String>, String> {
        if self.settings_dirty() {
            self.save_settings()
        } else {
            Ok(Vec::new())
        }
    }

    /// Save with the same words everywhere: the Settings save bar and
    /// Ctrl+S share this, so the result never reads two ways.
    fn log_corrections(&mut self, corrections: &[String]) {
        for c in corrections {
            self.push_log(format!("Settings corrected: {c}"), LogLevel::Warn);
        }
    }

    fn save_settings_ui(&mut self) {
        if self.update_phase.installing() {
            self.toast("Update is installing. Save when it finishes.".into(), false);
            return;
        }
        match self.save_settings() {
            Ok(corrections) => {
                for c in &corrections {
                    self.push_log(format!("Settings corrected: {c}"), LogLevel::Warn);
                }
                self.toast("Settings saved.".into(), true);
            }
            Err(e) => self.toast(format!("Save failed: {e}"), false),
        }
    }

    /// Add one exe to the per-app GPU list. Smart by default, so it
    /// uses the discrete GPU in Maximum plugged in and lets it sleep
    /// on battery. Duplicates and non-exe files are named, not added.
    /// Write one added app's GPU preference immediately and say
    /// exactly what Windows now holds. Adding an app or changing
    /// its choice used to do nothing until Save + a full mode
    /// apply, and Smart in Efficient plugged in resolves to system
    /// default: together that read as "it doesnt work". Now the
    /// preference lands at once (HKCU, no admin), settings save
    /// themselves, and the toast names the resolved value.
    fn apply_gpu_app_now(&mut self, app: &GpuApp) -> (String, bool) {
        // Resolve Smart against the mode actually running, not the
        // last verified one: an external plan switch makes the
        // historical mode the wrong answer. Mixed/Unknown fall back
        // to the last verified mode, then the picked target.
        let mode = match self.current {
            CurrentMode::Maximum => Mode::Maximum,
            CurrentMode::Efficient => Mode::Efficient,
            _ => match self.state.last_mode.as_deref() {
                Some("Efficient") => Mode::Efficient,
                Some("Maximum") => Mode::Maximum,
                _ => self.target,
            },
        };
        let (on_ac, hybrid, has_discrete) = match &self.hw {
            Some(hw) => {
                let real = real_gpus(&hw.gpus);
                let hybrid = real.iter().any(|g| is_integrated_gpu(g))
                    && real
                        .iter()
                        .any(|g| is_discrete_gpu(g) || !is_integrated_gpu(g));
                (
                    platform::power_source_now().or(hw.on_ac),
                    hybrid,
                    hw.has_discrete_gpu(),
                )
            }
            None => (None, true, true),
        };
        if !self.cfg.apply_gpu_preferences {
            return (
                format!(
                    "{} saved, but GPU preferences are turned off in Policies, so nothing was written.",
                    app.display_name()
                ),
                false,
            );
        }
        match platform::write_gpu_app_now(app, mode, on_ac, hybrid, has_discrete) {
            Ok((resolved, pref)) => {
                for line in platform::gpu_app_diagnostic_lines(app) {
                    self.push_log(line, LogLevel::Info);
                }
                let smart_note = if app.preference == 0 && pref != 2 {
                    " Smart is not Discrete here: pick Discrete to force the discrete GPU in every mode."
                } else {
                    ""
                };
                (
                    format!(
                        "{} set to {} ({pref}) now for {resolved}. Restart the app to move it.{smart_note}",
                        app.display_name(),
                        gpu_pref_label(pref)
                    ),
                    true,
                )
            }
            Err(e) => (e, false),
        }
    }

    /// One app's (exists, running, Windows readback), cached ~2 s
    /// per app. app_running enumerates every process on the
    /// machine; doing that plus the registry readback and is_file
    /// for every listed app on every Settings frame was the
    /// biggest CPU cost in the app while the page was open.
    fn gpu_app_status_cached(&mut self, path: &str) -> (bool, bool, Option<u32>) {
        if let Some(&(at, exists, running, readback)) = self.gpu_app_status.get(path) {
            if cache_fresh(Some(at.elapsed()), Duration::from_secs(2)) {
                return (exists, running, readback);
            }
        }
        let status = (
            std::path::Path::new(path).is_file(),
            platform::app_running(std::path::Path::new(path)),
            platform::gpu_app_readback(path),
        );
        self.gpu_app_status.insert(
            path.to_string(),
            (Instant::now(), status.0, status.1, status.2),
        );
        status
    }

    fn add_gpu_app(&mut self, path: std::path::PathBuf) {
        if self.update_phase.installing() {
            self.toast(
                "Update is installing. Add the app when it finishes.".into(),
                false,
            );
            return;
        }
        let picked = path.display().to_string();
        // Discord and friends: the picked file is often Update.exe
        // or an old version folder. Store the real program exe.
        let path_text = platform::resolve_gpu_app_path(&picked);
        let is_exe = std::path::Path::new(&path_text)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !is_exe || !std::path::Path::new(&path_text).is_file() {
            self.toast(
                format!("{picked} is not an app .exe file, so it was not added."),
                false,
            );
            return;
        }
        if self.cfg.gpu_apps.iter().any(|a| {
            gpu_app_claim_keys(&a.path)
                .iter()
                .any(|k| gpu_app_claim_keys(&path_text).contains(k))
        }) {
            self.toast("That app is already in the list.".into(), true);
            return;
        }
        if self.cfg.gpu_apps.len() >= 64 {
            self.toast("The list holds 64 apps. Remove one first.".into(), false);
            return;
        }
        let app = GpuApp {
            path: path_text,
            preference: 0,
        };
        self.cfg.gpu_apps.push(app.clone());
        match self.save_settings() {
            Ok(corrections) => self.log_corrections(&corrections),
            Err(e) => {
                self.toast(format!("Save failed: {e}"), false);
                return;
            }
        }
        let (msg, ok) = self.apply_gpu_app_now(&app);
        self.toast(msg, ok);
    }

    /// Restart an added app in the background: graceful close, wait,
    /// relaunch. The result lands as a toast; the UI never freezes
    /// waiting for another program to close.
    fn restart_gpu_app(&mut self, path: String) {
        if self.notice_rx.is_some() {
            self.toast(
                "A restart is already running. Wait for it to finish.".into(),
                false,
            );
            return;
        }
        if self.update_phase.installing() {
            self.toast(
                "Update is installing. Restart the app when it finishes.".into(),
                false,
            );
            return;
        }
        self.gpu_app_status.remove(&path);
        let pref = platform::gpu_app_readback(&path);
        let (tx, rx) = channel();
        self.notice_rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = platform::restart_app(std::path::Path::new(&path), pref);
            let _ = tx.send(match result {
                Ok(msg) => (msg, true),
                Err(e) => (e, false),
            });
            ctx.request_repaint();
        });
        self.toast("Restarting the app...".into(), true);
    }

    /// Save before a restart-style exit (admin relaunch, update
    /// install) that closes this window without a close prompt, so
    /// unsaved settings are never thrown away silently. A failed
    /// save stops the exit and says what to do.
    fn save_before_exit(&mut self) -> bool {
        if !self.settings_dirty() {
            return true;
        }
        match self.save_settings() {
            Ok(corrections) => {
                for c in &corrections {
                    self.push_log(format!("Settings corrected: {c}"), LogLevel::Warn);
                }
                self.push_log(
                    "Unsaved settings saved before restart.".into(),
                    LogLevel::Ok,
                );
                true
            }
            Err(e) => {
                self.toast(format!("Save failed: {e}. Fix it, then try again."), false);
                false
            }
        }
    }

    fn apply(&mut self, mode: Mode) {
        if self.busy || self.detecting || self.update_phase.busy() {
            return;
        }
        // Apply saves dirty settings first, so what is on screen is
        // what gets applied. Clean settings skip the write: a locked
        // or read-only config must not block applying valid values.
        match self.save_settings_if_dirty() {
            Ok(corrections) => {
                for c in corrections {
                    self.push_log(format!("Settings corrected: {c}"), LogLevel::Warn);
                }
            }
            Err(e) => {
                self.toast(format!("Settings could not be saved: {e}"), false);
                return;
            }
        }
        self.busy = true;
        self.busy_since = Some(Instant::now());
        self.busy_job = "Apply";
        self.busy_warned = false;
        self.progress = 0.0;
        self.progress_label = format!("Applying {}...", mode.label());
        self.last_logged_progress.clear();
        self.drift.clear();
        self.push_log(
            format!("Settings saved. --- Apply {} ---", mode.label()),
            LogLevel::Info,
        );
        let cfg = self.cfg.clone();
        let hw = self.hw.clone().unwrap_or_default();
        self.spawn(WorkerJob::Apply, move |tx, ctx| {
            let tx_progress = tx.clone();
            let ctx_progress = ctx.clone();
            let mut progress = move |label: String, frac: f32| {
                let _ = tx_progress.send(Msg::Progress(label, frac));
                ctx_progress.request_repaint();
            };
            let report = platform::apply(mode, &cfg, &hw, &mut progress);
            let _ = tx.send(Msg::Done(Box::new(report)));
            ctx.request_repaint();
        });
    }

    fn drift_async(&mut self) {
        if self.busy || self.detecting || self.update_phase.busy() {
            return;
        }
        // Same rules as Apply: save dirty settings first, so drift
        // never reports against stale or unsaved settings.
        match self.save_settings_if_dirty() {
            Ok(corrections) => {
                for c in corrections {
                    self.push_log(format!("Settings corrected: {c}"), LogLevel::Warn);
                }
            }
            Err(e) => {
                self.toast(format!("Settings could not be saved: {e}"), false);
                return;
            }
        }
        self.busy = true;
        self.busy_since = Some(Instant::now());
        self.busy_job = "Drift check";
        self.busy_warned = false;
        self.progress = 0.0;
        self.progress_label = format!("Checking {} drift...", self.target.label());
        let cfg = self.cfg.clone();
        let mode = self.target;
        self.spawn(WorkerJob::Drift, move |tx, ctx| {
            let lines = platform::drift_check(mode, &cfg);
            let _ = tx.send(Msg::Drift(lines));
            ctx.request_repaint();
        });
    }

    fn rollback_async(&mut self) {
        if self.busy || self.detecting || self.update_phase.busy() {
            return;
        }
        self.busy = true;
        self.busy_since = Some(Instant::now());
        self.busy_job = "Rollback";
        self.busy_warned = false;
        self.progress = 0.0;
        self.progress_label = "Rolling back...".into();
        self.push_log("--- Roll back ---".into(), LogLevel::Info);
        self.spawn(WorkerJob::Rollback, move |tx, ctx| {
            let result = platform::rollback_last();
            let _ = tx.send(Msg::RolledBack(result));
            ctx.request_repaint();
        });
    }

    fn check_updates(&mut self, manual: bool) {
        if self.update_rx.is_some() || self.update_phase.busy() {
            // A manual click during the startup check adopts that
            // check: it shows Checking and reports its result,
            // instead of looking dead.
            if manual && self.update_rx.is_some() && !self.update_phase.busy() {
                self.update_manual = true;
                self.update_phase = UpdatePhase::Checking;
            }
            return;
        }
        self.update_manual = manual;
        if manual {
            self.update_phase = UpdatePhase::Checking;
        }
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check_latest());
            ctx.request_repaint();
        });
    }

    /// Banner shows once per version (Later dismisses that version),
    /// badge stays while a release waits. Checks off = no nag,
    /// unless the user just checked by hand.
    fn update_banner_shows(&self) -> bool {
        update::update_banner_visible(
            self.update_release.as_ref().map(|r| r.version.as_str()),
            &self.state.update_dismissed_version,
            self.cfg.check_updates,
            self.update_found_manually,
        ) && !matches!(
            self.update_phase,
            UpdatePhase::Restarting | UpdatePhase::Failed(_)
        )
    }

    fn dismiss_update(&mut self) {
        if let Some(version) = self.update_release.as_ref().map(|r| r.version.clone()) {
            self.state.update_dismissed_version = version;
            self.save_state_logged();
            self.push_log(
                format!(
                    "Update {} postponed. It stays in About when you want it.",
                    self.state.update_dismissed_version
                ),
                LogLevel::Info,
            );
        }
    }

    fn poll_update(&mut self, ctx: &egui::Context) {
        // Download progress: drain to the latest, repaint on change.
        if let Some(rx) = &self.update_progress_rx {
            let mut latest = None;
            while let Ok(progress) = rx.try_recv() {
                latest = Some(progress);
            }
            if let Some(progress) = latest {
                self.update_phase = match progress {
                    update::UpdateProgress::Downloading { done, total } => {
                        UpdatePhase::Downloading { done, total }
                    }
                    update::UpdateProgress::Verifying => UpdatePhase::Verifying,
                    update::UpdateProgress::Installing => UpdatePhase::Installing,
                };
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.update_install_rx {
            match rx.try_recv() {
                Ok(Ok(exe)) => {
                    self.update_install_rx = None;
                    self.update_progress_rx = None;
                    self.update_ready_exe = Some(exe);
                    self.reopen_updated(ctx);
                }
                Ok(Err(e)) => {
                    self.update_install_rx = None;
                    self.update_progress_rx = None;
                    self.update_phase = UpdatePhase::Failed(e.clone());
                    self.push_log(format!("Update failed: {e}."), LogLevel::Error);
                    self.toast("Update failed. See About for the reason.".into(), false);
                }
                Err(TryRecvError::Disconnected) => {
                    self.update_install_rx = None;
                    self.update_progress_rx = None;
                    if self.update_phase.busy() {
                        self.update_phase =
                            UpdatePhase::Failed("the update task stopped unexpectedly".into());
                    }
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let Some(rx) = &self.update_rx else { return };
        match rx.try_recv() {
            Ok(Ok(release)) => {
                self.update_rx = None;
                if update::is_newer(&release.version, APP_VERSION) {
                    self.update_found_manually = self.update_manual;
                    self.update_phase = UpdatePhase::Available;
                    self.push_log(
                        format!(
                            "Update available: {} (you have {}). Banner and About can install it.",
                            release.version, APP_VERSION
                        ),
                        LogLevel::Info,
                    );
                    // Notify visibly: toast now, banner on Dashboard,
                    // badge on About, status line until dismissed.
                    self.toast(
                        format!(
                            "Update {} available. See the banner or About.",
                            release.version
                        ),
                        true,
                    );
                    self.update_notes = update::parse_notes(&release.notes);
                    self.update_release = Some(release);
                } else {
                    self.update_phase = UpdatePhase::UpToDate;
                    self.update_release = None;
                    self.update_notes.clear();
                    if self.update_manual {
                        self.toast("Already on the latest version.".into(), true);
                    }
                }
            }
            Ok(Err(e)) => {
                self.update_rx = None;
                // Startup check fails quietly (offline, no release yet):
                // a log note only, never a Problem. Manual check reports
                // with its reason and stays retryable from About.
                self.update_phase = if self.update_manual {
                    UpdatePhase::Failed(format!("check failed: {e}"))
                } else {
                    UpdatePhase::Idle
                };
                self.push_log(format!("Update check: {e}."), LogLevel::Info);
                if self.update_manual {
                    self.toast(format!("Update check failed: {e}"), false);
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.update_rx = None;
                if self.update_phase == UpdatePhase::Checking {
                    // The check thread died without answering (panic,
                    // killed): a manual check must say so and stay
                    // retryable, not slide back to Idle as if nothing
                    // was asked. The startup check stays quiet by
                    // design.
                    if self.update_manual {
                        self.update_phase =
                            UpdatePhase::Failed("the update check stopped unexpectedly".into());
                        self.push_log("Update check stopped unexpectedly.".into(), LogLevel::Error);
                        self.toast(
                            "Update check failed: the update check stopped unexpectedly".into(),
                            false,
                        );
                    } else {
                        self.update_phase = UpdatePhase::Idle;
                    }
                }
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    /// Installed: reopen the new exe, then close this window cleanly
    /// from the UI thread. The new copy waits for the single-instance
    /// mutex, so it can never land on "already running". A failed
    /// spawn keeps this window open with a retry that only reopens.
    fn reopen_updated(&mut self, ctx: &egui::Context) {
        if !reopen_update_allowed(
            self.busy,
            self.detecting,
            self.notice_rx.is_some(),
            &self.update_phase,
        ) {
            if self.update_ready_exe.is_some()
                && !matches!(self.update_phase, UpdatePhase::Restarting)
            {
                self.update_phase = UpdatePhase::Failed(
                    "the update is installed; reopen it from About when the current task finishes"
                        .into(),
                );
            }
            return;
        }
        let Some(exe) = self.update_ready_exe.clone() else {
            return;
        };
        // Settings edited while the download ran are saved before
        // this window closes; a failed save keeps it open with a
        // retry that only reopens.
        if !self.save_before_exit() {
            self.update_phase = UpdatePhase::Failed(
                "the update is installed, but unsaved settings could not be saved; fix that, then retry to reopen".into(),
            );
            return;
        }
        match update::relaunch_updated(&exe) {
            Ok(()) => {
                self.update_phase = UpdatePhase::Restarting;
                self.push_log(
                    "Update installed. Reopening the updated app.".into(),
                    LogLevel::Ok,
                );
                self.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                self.update_phase = UpdatePhase::Failed(format!(
                    "{e}. The update is installed on disk; reopen AetherMode to use it"
                ));
                self.toast(
                    "Update installed, reopen failed. Retry in About.".into(),
                    false,
                );
            }
        }
    }

    fn install_update(&mut self) {
        // The reopen guard applies only to reopening an installed
        // update. A fresh download may start while a scan or an
        // app restart runs; reopen_updated re-checks the guard
        // when the install lands and defers the reopen honestly.
        let reopening =
            self.update_ready_exe.is_some() || matches!(self.update_phase, UpdatePhase::Restarting);
        if reopening
            && !reopen_update_allowed(
                self.busy,
                self.detecting,
                self.notice_rx.is_some(),
                &self.update_phase,
            )
        {
            self.toast(
                if matches!(self.update_phase, UpdatePhase::Restarting) {
                    "The updated app is already reopening.".into()
                } else if self.notice_rx.is_some() && !self.busy && !self.detecting {
                    "Wait for the app restart to finish before reopening the updated app.".into()
                } else {
                    "Wait for the current task to finish before reopening the updated app.".into()
                },
                false,
            );
            return;
        }
        // Retry after a failed reopen only reopens; no re-download.
        // Already restarting with nothing to reopen: never fall
        // through into a fresh download mid-restart.
        if self.update_ready_exe.is_some() {
            let ctx = self.ctx.clone();
            self.reopen_updated(&ctx);
            return;
        }
        if matches!(self.update_phase, UpdatePhase::Restarting) {
            return;
        }
        let Some(release) = self.update_release.clone() else {
            return;
        };
        if self.update_phase.busy() || self.busy {
            return;
        }
        let Some(asset) = release.asset.clone() else {
            self.toast(
                "This release has no AetherMode.exe to install. Use View release to download it by hand.".into(),
                false,
            );
            return;
        };
        // Installing restarts the app: save first, never lose edits.
        if !self.save_before_exit() {
            return;
        }
        self.update_phase = UpdatePhase::Downloading {
            done: 0,
            total: asset.size,
        };
        let (tx, rx) = channel();
        self.update_install_rx = Some(rx);
        let (ptx, prx) = channel();
        self.update_progress_rx = Some(prx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let pctx = ctx.clone();
            let mut last_pct = u64::MAX;
            let result = update::download_and_install_progress(&release, &mut |progress| {
                // Coalesce byte progress to whole percents so the UI
                // channel never floods on a fast connection.
                let send = match progress {
                    update::UpdateProgress::Downloading { done, total } if total > 0 => {
                        let pct = done.saturating_mul(100) / total;
                        if pct != last_pct {
                            last_pct = pct;
                            true
                        } else {
                            false
                        }
                    }
                    _ => true,
                };
                if send {
                    let _ = ptx.send(progress);
                    pctx.request_repaint();
                }
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.push_log(
            "Update download started. It installs and reopens when verified.".into(),
            LogLevel::Info,
        );
    }

    fn poll(&mut self) {
        let Some(rx) = self.rx.take() else { return };
        let mut disconnected = false;
        let mut spawned_new = false;
        loop {
            match rx.try_recv() {
                Ok(Msg::Progress(label, frac)) => {
                    self.progress = if frac.is_finite() {
                        frac.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    // Coalesce: the label updates every message, the log
                    // only records step changes.
                    // One line per step, not per value: the counter
                    // in "Writing power values (57/152)" is progress
                    // inside one step and used to mint 152 log lines.
                    let key = progress_log_key(&label).to_string();
                    if key != self.last_logged_progress {
                        self.push_log_group(
                            format!("[{:>3.0}%] {key}", self.progress * 100.0),
                            LogLevel::Info,
                            LogGroup::Apply,
                        );
                        self.last_logged_progress = key;
                    }
                    self.progress_label = label;
                }
                Ok(Msg::Done(report)) => {
                    self.has_backup_cache = None;
                    self.busy = false;
                    self.busy_since = None;
                    self.progress = 1.0;
                    self.progress_label = report.headline();
                    let level = if report.rollback_error.is_some()
                        || report.rolled_back
                        || report.failures() > 0
                    {
                        LogLevel::Error
                    } else {
                        LogLevel::Ok
                    };
                    self.push_log_group(report.headline(), level, LogGroup::Apply);
                    for s in &report.steps {
                        self.push_log_group(
                            format!(
                                "[{}] {} - {}",
                                if s.ok { "OK" } else { "FAILED" },
                                s.name,
                                s.detail
                            ),
                            if s.ok { LogLevel::Ok } else { LogLevel::Error },
                            LogGroup::Apply,
                        );
                    }
                    for v in &report.verify {
                        let level = verify_log_level(v);
                        self.push_log_group(v.clone(), level, LogGroup::Verify);
                    }
                    for m in &report.manual {
                        // Guidance, not a warning: a perfect apply must
                        // read 0 warnings, matching Problems found.
                        let group = if m.contains(": Why: ") {
                            LogGroup::Why
                        } else {
                            LogGroup::Manual
                        };
                        self.push_log_group(m.clone(), LogLevel::Info, group);
                    }
                    let ok = report.fully_verified() && !report.aborted_before_changes();
                    if !ok && !report.aborted_before_changes() {
                        // A partly-applied mode replaces the verified
                        // one: the saved green claim must not survive
                        // it. last_mode stays as history; verify_ok
                        // is the claim, and it retires here.
                        self.state.verify_ok = false;
                        self.drift.clear();
                        self.save_state_logged();
                    }
                    if ok {
                        self.state.last_mode = Some(report.mode.clone());
                        self.state.last_apply_time = report.finished_at.clone();
                        self.state.verify_ok = true;
                        // First verified apply finishes the guide for
                        // good, even after a later rollback.
                        self.state.guide_done = true;
                        self.guide_reshown = false;
                        self.save_state_logged();
                    }
                    self.toast(report.headline(), ok);
                    self.verify_expanded = false;
                    self.last_report = Some(*report);
                    self.diag_dirty = true;
                    // Re-detect on a fresh channel. The old receiver is
                    // finished; keeping it would report a phantom crash.
                    self.rx = None;
                    self.worker_job = None;
                    self.detect_async();
                    spawned_new = self.rx.is_some();
                    break;
                }
                Ok(Msg::Detected(mut hw, current)) => {
                    self.detecting = false;
                    self.worker_job = None;
                    self.current = current;
                    if !self.first_detect_done {
                        self.first_detect_done = true;
                        for line in hw.summary_lines() {
                            self.push_log_group(line, LogLevel::Info, LogGroup::Scan);
                        }
                        if let Some(line) = discovered_apps_summary_line(
                            &hw,
                            match current {
                                CurrentMode::Maximum => Some(Mode::Maximum),
                                CurrentMode::Efficient => Some(Mode::Efficient),
                                _ => None,
                            },
                            &self.cfg,
                        ) {
                            self.push_log_group(line, LogLevel::Info, LogGroup::Scan);
                        }
                        if self.first_run {
                            self.tab = Tab::Scan;
                            self.push_log(
                                "First launch: full scan shown. Every derived setting explains itself.".into(),
                                LogLevel::Info,
                            );
                        }
                    } else {
                        self.push_log(
                            format!(
                                "Hardware re-detected. Current mode: {}.",
                                current_mode_display(current, &hw.active_plan)
                            ),
                            LogLevel::Info,
                        );
                    }
                    self.sensors.battery_percent = hw.battery_percent;
                    self.sensors.on_ac = hw.on_ac;
                    self.sensors.discharge_watts = hw.discharge_watts;
                    self.sensors.charge_watts = hw.charge_watts;
                    self.last_sensor_poll = None;
                    // Diagnose reads this to flag a drifted mode plan;
                    // without it the Mixed case is invisible to it.
                    hw.current_mode = current;
                    self.hw = Some(*hw);
                    self.diag_dirty = true;
                }
                Ok(Msg::Drift(lines)) => {
                    self.busy = false;
                    self.busy_since = None;
                    self.worker_job = None;
                    for line in &lines {
                        let level = drift_log_level(line);
                        self.push_log_group(line.clone(), level, LogGroup::Apply);
                    }
                    self.drift = lines;
                    // The log and the verify table carry the detail, but
                    // neither says the result at a glance: apply and
                    // rollback both toast, a finished drift check did
                    // not, so a user who clicked it and looked away
                    // missed whether anything drifted.
                    if let Some((text, ok)) = drift_toast(&self.drift) {
                        self.toast(text, ok);
                    }
                }
                Ok(Msg::RolledBack(result)) => {
                    self.has_backup_cache = None;
                    self.busy = false;
                    self.busy_since = None;
                    // Either way the mode the report verified is no
                    // longer the state on the machine, so the green
                    // Verified claim retires with it: mark the
                    // report (history stays readable) and clear the
                    // saved verify flag and stale drift rows.
                    self.state.verify_ok = false;
                    self.drift.clear();
                    self.verify_cache = None;
                    match result {
                        Ok(msg) => {
                            if let Some(r) = &mut self.last_report {
                                r.rolled_back = true;
                            }
                            self.push_log(msg.clone(), LogLevel::Ok);
                            self.toast("Rollback complete.".into(), true);
                            self.state.last_mode = None;
                            self.state.last_apply_time.clear();
                            self.save_state_logged();
                        }
                        Err(e) => {
                            if let Some(r) = &mut self.last_report {
                                r.rollback_error = Some(e.clone());
                            }
                            self.save_state_logged();
                            self.push_log(e.clone(), LogLevel::Error);
                            self.toast(e, false);
                        }
                    }
                    self.diag_dirty = true;
                    self.rx = None;
                    self.worker_job = None;
                    self.detect_async();
                    spawned_new = self.rx.is_some();
                    break;
                }
                Ok(Msg::Panicked(msg)) => {
                    self.busy = false;
                    self.busy_since = None;
                    self.detecting = false;
                    let job = self.worker_job.take();
                    if worker_recovery_redetects(job) {
                        // A mutating worker may have changed/
                        // activated plans before dying: retire the
                        // verified claim and re-read the machine
                        // instead of presenting the pre-crash plan
                        // as current.
                        self.state.verify_ok = false;
                        self.drift.clear();
                        self.save_state_logged();
                    }
                    // Detect/Drift changed nothing: report and
                    // stop. Re-detecting after a Detect panic
                    // loops on the same failure, and retiring
                    // the verified claim for a read-only job
                    // throws away a claim nothing invalidated.
                    self.push_log(msg.clone(), LogLevel::Error);
                    self.toast(msg, false);
                    self.rx = None;
                    if worker_recovery_redetects(job) {
                        self.detect_async();
                        spawned_new = self.rx.is_some();
                    }
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if spawned_new {
            // A follow-up job (re-detect) already owns self.rx.
        } else if disconnected {
            if self.busy || self.detecting {
                // Worker ended without a terminal message: same
                // handling as a panic, by job kind. Only a
                // mutating job retires the verified claim and
                // re-detects; Detect/Drift report and stop.
                self.busy = false;
                self.busy_since = None;
                self.detecting = false;
                let job = self.worker_job.take();
                if worker_recovery_redetects(job) {
                    self.state.verify_ok = false;
                    self.drift.clear();
                    self.save_state_logged();
                }
                let msg = job
                    .map(|job| job.disconnected_message())
                    .unwrap_or(
                        "Background task ended unexpectedly. It may have partly changed power settings; re-detecting the current state.",
                    )
                    .to_string();
                self.push_log(msg.clone(), LogLevel::Error);
                self.toast(msg, false);
                // Mirror the Panicked branch: clear the dead
                // receiver BEFORE detect_async installs the new
                // one, and keep the new receiver. Clearing after
                // wedged detecting=true with no receiver, so
                // polling and Re-scan both dead-ended.
                self.rx = None;
                if worker_recovery_redetects(job) {
                    // The re-detect owns the new self.rx and
                    // detecting; nothing after this clears either.
                    self.detect_async();
                }
            } else {
                self.worker_job = None;
                self.rx = None;
            }
        } else {
            self.rx = Some(rx);
        }
    }

    fn set_theme_pref(&mut self, pref: ThemePreference) {
        if self.update_phase.installing() {
            return;
        }
        self.theme_pref = pref;
        self.state.theme = pref.label().into();
        self.save_state_logged();
        self.apply_theme_kind(pref.resolve(platform::system_apps_use_light_theme()));
    }

    fn set_live_speed(&mut self, speed: LiveUpdateSpeed) {
        if self.update_phase.installing() {
            return;
        }
        if speed == self.live_speed {
            return;
        }
        self.live_speed = speed;
        self.state.live_update_speed = speed.label().into();
        self.save_state_logged();
        // Resuming reads at once instead of waiting out the old
        // interval; pausing lets an in-flight reading land, then the
        // poll chain stops arming wake-ups.
        self.last_sensor_poll = None;
        self.toast(
            format!("Live updates: {}. {}", speed.title(), speed.summary()),
            true,
        );
    }

    fn apply_theme_kind(&mut self, kind: ThemeKind) {
        self.theme_kind = kind;
        self.pal = theme::palette(kind);
        theme::apply_visuals(&self.ctx, &self.pal, self.reduced_motion);
        platform::set_titlebar_theme(self.hwnd, kind == ThemeKind::Dark);
    }

    /// Re-read the Windows Animation effects switch at most every
    /// 5 seconds, only on frames that happen anyway: flipping it in
    /// Windows Settings is picked up on the next interaction or
    /// dashboard reading, before any animation would run, and an
    /// idle window arms no wake-up for it.
    fn follow_reduced_motion(&mut self, ctx: &egui::Context) {
        let due = self
            .last_motion_check
            .map(|t| t.elapsed() >= Duration::from_secs(5))
            .unwrap_or(true);
        if !due {
            return;
        }
        self.last_motion_check = Some(Instant::now());
        let reduced = reduced_motion(platform::system_animations_enabled());
        if reduced != self.reduced_motion {
            self.reduced_motion = reduced;
            theme::apply_visuals(ctx, &self.pal, reduced);
            ctx.request_repaint();
        }
    }

    /// While following System, re-read the Windows app mode at most
    /// every 5 seconds so flipping Windows between light and dark is
    /// picked up without a restart, at near-zero idle cost. Pinned
    /// Dark/Light never reads the registry.
    fn follow_system_theme(&mut self, ctx: &egui::Context) {
        if self.theme_pref != ThemePreference::System {
            return;
        }
        let due = self
            .last_theme_check
            .map(|t| t.elapsed() >= Duration::from_secs(5))
            .unwrap_or(true);
        if due {
            self.last_theme_check = Some(Instant::now());
            let kind = self
                .theme_pref
                .resolve(platform::system_apps_use_light_theme());
            if kind != self.theme_kind {
                self.apply_theme_kind(kind);
            }
        }
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if !minimized {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
    }
}

// ---------------------------------------------------------------- helpers
fn truncate(s: &str, max: usize) -> String {
    truncate_chars(s, max)
}

fn level_color(p: &Palette, level: LogLevel) -> egui::Color32 {
    match level {
        LogLevel::Info => p.dim,
        LogLevel::Ok => p.success,
        LogLevel::Warn => p.warning,
        LogLevel::Error => p.danger,
    }
}

/// Big section heading with one short muted line: the skim hierarchy.
fn section_head(ui: &mut egui::Ui, p: &Palette, title: &str, sub: &str) {
    ui.label(theme::rt(title, F::Sb, 19.0, p.text));
    if !sub.is_empty() {
        ui.add_space(G1);
        ui.label(theme::rt(sub, F::Reg, 13.0, p.dim));
    }
}

/// One hardware tile: icon, label, big value, one short line, optional
/// warning chip and small value chips (panel rates, extra vendor apps).
struct Tile {
    glyph: &'static str,
    label: &'static str,
    value: String,
    detail: String,
    warn: Option<String>,
    chips: Vec<String>,
}

fn hardware_tiles(ui: &mut egui::Ui, p: &Palette, tiles: &[Tile], cols: usize) {
    let rows = tiles.len().div_ceil(cols);
    for row in 0..rows {
        if row > 0 {
            ui.add_space(G3);
        }
        let start = row * cols;
        let count = (tiles.len() - start).min(cols);
        // Row height is exact: as tall as the tallest tile in the row.
        // A detail that does not fit one line wraps to a second line
        // instead of being cut off, and the chip row keeps its own
        // space below it. Same column math as card_row, gap G3.
        let total_w = ui.available_width();
        let col_w = ((total_w - G3 * (cols.saturating_sub(1)) as f32) / cols as f32).max(0.0);
        let inner_w = (col_w - PAD_CARD * 2.0).max(0.0);
        let detail_font = theme::font_id(F::Reg, 13.0);
        let line_h = theme::wrapped_height(ui, "Ag", detail_font.clone(), inner_w.max(40.0));
        let row_h = tiles[start..start + count]
            .iter()
            .map(|tile| {
                // Measured detail height, uncapped: capping at two
                // lines elided a long storage/battery detail at
                // narrow tile widths instead of growing the row.
                let detail_h = if tile.detail.is_empty() {
                    line_h
                } else {
                    theme::wrapped_height(ui, &tile.detail, detail_font.clone(), inner_w)
                        .max(line_h)
                };
                theme::hardware_tile_height(detail_h, !tile.chips.is_empty())
            })
            .fold(0.0_f32, f32::max);
        // Short last row keeps column width: tiles line up with the
        // rows above instead of stretching into a dead slab.
        card_row_cols(ui, p, count, cols, row_h, G3, |ui, i| {
            let tile = &tiles[start + i];
            let r = ui.max_rect();
            let painter = ui.painter();
            let chip = egui::Rect::from_min_size(r.min, egui::vec2(32.0, 32.0));
            painter.rect_filled(chip, R_CTRL, theme::tint(p, p.accent_text));
            painter.rect_stroke(chip, R_CTRL, Stroke::new(1.0_f32, p.border));
            theme::paint_centered(
                painter,
                chip.center(),
                tile.glyph,
                theme::icon_font(17.0),
                p.accent_text,
            );
            theme::paint_left_centered(
                painter,
                r.left() + 32.0 + G2,
                chip.center().y,
                tile.label,
                theme::font_id(F::Sb, 11.5),
                p.dim,
            );
            if let Some(warn) = &tile.warn {
                let font = theme::font_id(F::Sb, 11.0);
                let tw = theme::text_width(ui, warn, font.clone());
                // Badge capped clear of the label column; a long
                // warning elides inside it instead of painting
                // over the label or past the tile edge.
                let badge_w = (tw + G4).min((r.width() - 32.0 - G2 - G2).max(0.0));
                let badge = egui::Rect::from_min_size(
                    egui::Pos2::new(r.right() - badge_w, r.top() + G1),
                    egui::vec2(badge_w, 24.0),
                );
                painter.rect_filled(badge, 12.0, theme::tint(p, p.warning));
                painter.rect_stroke(
                    badge,
                    12.0,
                    Stroke::new(1.0_f32, p.warning.gamma_multiply(0.4)),
                );
                theme::paint_elided(
                    painter,
                    badge.shrink2(egui::vec2(G2, 0.0)),
                    warn,
                    font,
                    p.warning,
                    false,
                );
            }
            // Big value, shrunk to the tile, elided only at the
            // floor size so it never paints past the tile edge.
            theme::paint_shrunk_left(
                ui,
                painter,
                r.left(),
                r.top() + theme::HW_TILE_VALUE_CY,
                &tile.value,
                24.0,
                15.0,
                r.width(),
                p.text,
            );
            if !tile.detail.is_empty() {
                // Wrapped detail, top-aligned on the shared tile
                // grid; the row height was measured from this same
                // text, so every line fits. The chip row below
                // keeps its reserved space, so detail and chips
                // never touch.
                let chips_h = if tile.chips.is_empty() {
                    0.0
                } else {
                    G2 + theme::H_PILL
                };
                let detail_h =
                    (r.bottom() - chips_h - (r.top() + theme::HW_TILE_DETAIL_TOP)).max(0.0);
                theme::paint_wrapped(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(r.left(), r.top() + theme::HW_TILE_DETAIL_TOP),
                        egui::vec2(r.width(), detail_h),
                    ),
                    &tile.detail,
                    theme::font_id(F::Reg, 13.0),
                    p.dim,
                );
            }
            if !tile.chips.is_empty() {
                let mut x = r.left();
                let y = r.bottom() - theme::H_PILL;
                for (ci, text) in tile.chips.iter().enumerate() {
                    let font = theme::font_id(F::Med, 11.5);
                    let tw = theme::text_width(ui, text, font.clone());
                    let w = tw + G3;
                    // Reserve room for a +N chip: overflow is named,
                    // never silently dropped.
                    let remaining = tile.chips.len() - ci;
                    let reserve = if remaining > 1 { 40.0 } else { 0.0 };
                    if x + w + reserve > r.right() {
                        let more = format!("+{remaining}");
                        let mw = theme::text_width(ui, &more, font.clone()) + G3;
                        if x + mw <= r.right() {
                            let rect = egui::Rect::from_min_size(
                                egui::Pos2::new(x, y),
                                egui::vec2(mw, theme::H_PILL),
                            );
                            painter.rect_filled(rect, 12.0, p.raised);
                            painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, p.border));
                            theme::paint_centered(painter, rect.center(), &more, font, p.dim);
                        }
                        break;
                    }
                    let rect = egui::Rect::from_min_size(
                        egui::Pos2::new(x, y),
                        egui::vec2(w, theme::H_PILL),
                    );
                    painter.rect_filled(rect, 12.0, p.raised);
                    painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, p.border));
                    theme::paint_centered(painter, rect.center(), text, font, p.dim);
                    x += w + G1;
                }
            }
        });
    }
}

/// One check list: fixed check column, one straight text column,
/// exact row heights, one G2 between rows and nothing after the last.
/// Wrapped lines hang under the text, never under the check.
fn check_list(ui: &mut egui::Ui, p: &Palette, lines: &[impl AsRef<str>], size: f32) {
    let saved_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing.y = 0.0;
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            ui.add_space(G2);
        }
        let width = ui.available_width();
        let text_w = theme::check_text_width(width);
        let font = theme::font_id(F::Reg, size);
        let text_h = theme::wrapped_height(ui, line.as_ref(), font.clone(), text_w);
        let row_h = theme::check_row_height(text_h);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
        // Single line: text and check share one centre. Wrapped: the
        // check centres on the first line, text starts at the top.
        let text_y = if text_h <= theme::W_CHECK_ICON {
            rect.top() + (row_h - text_h) / 2.0
        } else {
            rect.top()
        };
        let painter = ui.painter();
        theme::paint_centered(
            painter,
            egui::pos2(
                rect.left() + theme::W_CHECK_ICON / 2.0,
                text_y + text_h.min(theme::W_CHECK_ICON) / 2.0,
            ),
            icons::CHECK,
            theme::icon_font(16.0),
            p.success,
        );
        theme::paint_wrapped(
            painter,
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + theme::W_CHECK_ICON + G2, text_y),
                egui::vec2(text_w, text_h),
            ),
            line.as_ref(),
            font,
            p.dim,
        );
    }
    ui.spacing_mut().item_spacing = saved_spacing;
}

/// Compact skim tiles for the dashboard: icon chip, label, big value and
/// one short line, in a full-width grid that stretches to the edges.
fn mini_tiles(ui: &mut egui::Ui, p: &Palette, tiles: &[Tile], cols: usize) {
    let rows = tiles.len().div_ceil(cols);
    for row in 0..rows {
        if row > 0 {
            ui.add_space(G2);
        }
        let start = row * cols;
        let count = (tiles.len() - start).min(cols);
        card_row_cols(ui, p, count, cols, 100.0, G3, |ui, i| {
            let tile = &tiles[start + i];
            let r = ui.max_rect();
            let painter = ui.painter();
            let chip = egui::Rect::from_min_size(
                egui::Pos2::new(r.left(), r.center().y - 16.0),
                egui::vec2(32.0, 32.0),
            );
            painter.rect_filled(chip, R_CTRL, theme::tint(p, p.accent_text));
            painter.rect_stroke(chip, R_CTRL, Stroke::new(1.0_f32, p.border));
            theme::paint_centered(
                painter,
                chip.center(),
                tile.glyph,
                theme::icon_font(17.0),
                p.accent_text,
            );
            let text_x = r.left() + 32.0 + G2;
            let text_w = (r.right() - text_x).max(40.0);
            theme::paint_elided(
                painter,
                egui::Rect::from_min_size(
                    egui::Pos2::new(text_x, r.top()),
                    egui::vec2(text_w, 16.0),
                ),
                tile.label,
                theme::font_id(F::Sb, 10.5),
                p.dim,
                false,
            );
            theme::paint_shrunk_left(
                ui,
                painter,
                text_x,
                r.top() + 32.0,
                &tile.value,
                17.0,
                13.0,
                text_w,
                p.text,
            );
            let detail = match &tile.warn {
                Some(warn) => format!("{warn} · {}", tile.detail),
                None => tile.detail.clone(),
            };
            if !detail.is_empty() {
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(text_x, r.top() + 44.0),
                        egui::vec2(text_w, 16.0),
                    ),
                    &detail,
                    theme::font_id(F::Reg, 11.5),
                    if tile.warn.is_some() {
                        p.warning
                    } else {
                        p.dim
                    },
                    false,
                );
            }
        });
    }
}

/// One Maximum/Efficient column: header, then check/skip rows with a short
/// note. Skipped rows are greyed and carry a Skipped chip.
fn plan_column(
    ui: &mut egui::Ui,
    p: &Palette,
    glyph: &str,
    title: &str,
    sub: &str,
    rows: &[PlanRow],
) {
    theme::card_title(ui, p, glyph, title, sub);
    ui.add_space(G2);
    ui.spacing_mut().item_spacing.y = 0.0;
    for row in rows {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 36.0), egui::Sense::hover());
        let painter = ui.painter();
        let (icon, color) = if row.applied {
            (icons::CHECK, p.success)
        } else {
            (icons::MINUS, p.faint)
        };
        painter.circle_filled(
            egui::Pos2::new(rect.left() + 11.0, rect.center().y),
            11.0,
            theme::tint(p, color),
        );
        theme::paint_centered(
            painter,
            egui::Pos2::new(rect.left() + 11.0, rect.center().y),
            icon,
            theme::icon_font(13.0),
            color,
        );
        let setting_w = 164.0_f32.min(width * 0.38);
        theme::paint_elided(
            painter,
            egui::Rect::from_min_size(
                egui::Pos2::new(rect.left() + 32.0, rect.top()),
                egui::vec2(setting_w, rect.height()),
            ),
            &row.setting,
            theme::font_id(F::Med, 13.5),
            if row.applied { p.text } else { p.faint },
            false,
        );
        let chip_w = if row.applied { 0.0 } else { 72.0 };
        let note_x = rect.left() + 32.0 + setting_w + G2;
        let note_w = (rect.right() - chip_w - G2 - note_x).max(40.0);
        let nbase = 13.0;
        let nw = theme::text_width(ui, &row.note, theme::font_id(F::Reg, nbase));
        let nsize = (nbase * (note_w / nw.max(1.0)).min(1.0)).max(10.5);
        theme::paint_elided(
            painter,
            egui::Rect::from_min_size(
                egui::Pos2::new(note_x, rect.top()),
                egui::vec2(note_w, rect.height()),
            ),
            &row.note,
            theme::font_id(F::Reg, nsize),
            if row.applied { p.dim } else { p.faint },
            false,
        );
        painter.line_segment(
            [
                egui::Pos2::new(rect.left() + 32.0, rect.bottom() - 0.5),
                egui::Pos2::new(rect.right(), rect.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, p.border.gamma_multiply(0.6)),
        );
        if !row.applied {
            let badge = egui::Rect::from_min_size(
                egui::Pos2::new(rect.right() - 64.0, rect.center().y - 12.0),
                egui::vec2(64.0, 24.0),
            );
            painter.rect_filled(badge, 12.0, p.raised);
            painter.rect_stroke(badge, 12.0, Stroke::new(1.0_f32, p.border));
            theme::paint_centered(
                painter,
                badge.center(),
                "Skipped",
                theme::font_id(F::Med, 11.0),
                p.faint,
            );
        }
    }
}

/// A row of equal-width, equal-height cards. Every card is painted at an
/// exact rect, so edges are flush and columns line up at any width.
fn card_row<F>(ui: &mut egui::Ui, p: &Palette, n: usize, height: f32, gap: f32, mut add: F)
where
    F: FnMut(&mut egui::Ui, usize),
{
    let total_w = ui.available_width();
    let col_w = ((total_w - gap * (n.saturating_sub(1)) as f32) / n as f32).max(0.0);
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(total_w, height), egui::Sense::hover());
    for i in 0..n {
        let x = row_rect.left() + i as f32 * (col_w + gap);
        let rect = egui::Rect::from_min_size(
            egui::Pos2::new(x, row_rect.top()),
            egui::vec2(col_w, height),
        );
        let shape = theme::card_shape(rect, p);
        ui.painter().add(shape);
        let inner = rect.shrink(PAD_CARD);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(ui.clip_rect().intersect(inner));
        add(&mut child, i);
    }
}

/// Card row where column width comes from the full grid (`cols`),
/// so a short last row lines up under the rows above.
fn card_row_cols<F>(
    ui: &mut egui::Ui,
    p: &Palette,
    n: usize,
    cols: usize,
    height: f32,
    gap: f32,
    mut add: F,
) where
    F: FnMut(&mut egui::Ui, usize),
{
    let total_w = ui.available_width();
    let col_w = ((total_w - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(0.0);
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(total_w, height), egui::Sense::hover());
    for i in 0..n {
        let x = row_rect.left() + i as f32 * (col_w + gap);
        let rect = egui::Rect::from_min_size(
            egui::Pos2::new(x, row_rect.top()),
            egui::vec2(col_w, height),
        );
        ui.painter().add(theme::card_shape(rect, p));
        let inner = rect.shrink(PAD_CARD);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(ui.clip_rect().intersect(inner));
        add(&mut child, i);
    }
}

/// Two-column row of equal-height cards whose height is computed by the
/// caller, so both cards end on the same line.
fn two_card_row<F, G>(ui: &mut egui::Ui, p: &Palette, height: f32, left: F, right: G)
where
    F: FnOnce(&mut egui::Ui),
    G: FnOnce(&mut egui::Ui),
{
    let total_w = ui.available_width();
    let gap = G3;
    let col_w = ((total_w - gap) / 2.0).max(0.0);
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(total_w, height), egui::Sense::hover());
    let rects = [
        egui::Rect::from_min_size(row_rect.min, egui::vec2(col_w, height)),
        egui::Rect::from_min_size(
            egui::Pos2::new(row_rect.left() + col_w + gap, row_rect.top()),
            egui::vec2(col_w, height),
        ),
    ];
    for r in rects {
        ui.painter().add(theme::card_shape(r, p));
    }
    let parent_clip = ui.clip_rect();
    let inner_l = rects[0].shrink(PAD_CARD);
    let mut l = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_l)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    l.set_clip_rect(parent_clip.intersect(inner_l));
    left(&mut l);
    let inner_r = rects[1].shrink(PAD_CARD);
    let mut r = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_r)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    r.set_clip_rect(parent_clip.intersect(inner_r));
    right(&mut r);
}

// ---------------------------------------------------------------- app shell
impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The window base colour, with its alpha: translucent when the
        // platform backdrop is active, fully opaque otherwise.
        self.pal.base.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Text size applies to every frame, including the
        // already-running window and modals.
        // Zoom factor, not pixels-per-point: ppp would cancel the
        // Windows display scaling (150% display + 100% text rendered
        // at 100% physical). Zoom multiplies the native DPI instead.
        ctx.set_zoom_factor(self.cfg.text_scale_factor());
        if self.already_running {
            self.already_running_ui(ctx);
            return;
        }
        if self.modal != Modal::None {
            // Arrow keys move focus spatially in egui; behind a
            // modal that would reach background controls. Modal
            // buttons need Tab/Enter/Esc only, so arrows stop here.
            // Tab is consumed too and handed to the modal: egui's
            // own Tab movement fought the manual trap and made
            // Confirm/Discard unreachable.
            self.modal_tab = ctx.input_mut(|i| {
                for key in [
                    egui::Key::ArrowUp,
                    egui::Key::ArrowDown,
                    egui::Key::ArrowLeft,
                    egui::Key::ArrowRight,
                ] {
                    i.consume_key(egui::Modifiers::NONE, key);
                }
                if i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab) {
                    Some(true)
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                    Some(false)
                } else {
                    None
                }
            });
        } else {
            self.modal_tab = None;
        }
        if update_confirm_due(self.frames_completed, self.update_confirmed) {
            // A whole frame completed and was presented, and this
            // second frame started: if this copy came from an
            // update, it works — clear the pending marker and the
            // old exe. Confirming at the first frame's start would
            // clear the rollback before anything was shown.
            self.update_confirmed = true;
            update::confirm_update_started();
        }
        self.poll();
        if let Some(rx) = &self.notice_rx {
            match rx.try_recv() {
                Ok((msg, ok)) => {
                    self.toast(msg, ok);
                    self.notice_rx = None;
                }
                Err(TryRecvError::Disconnected) => self.notice_rx = None,
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
        }
        // Drag an app .exe onto the window to add it to the GPU list,
        // the same gesture as dropping it on a shortcut.
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty()
            && self.modal == Modal::None
            && !self.busy
            && !self.update_phase.installing()
        {
            self.tab = Tab::Settings;
            for path in dropped {
                self.add_gpu_app(path);
            }
        }
        self.follow_reduced_motion(ctx);
        self.follow_system_theme(ctx);
        self.poll_update(ctx);
        self.poll_sensors(ctx);
        #[cfg(debug_assertions)]
        {
            self.frame_count += 1;
            if let Ok(path) = std::env::var("AETHERMODE_FRAME_LOG") {
                let _ = std::fs::write(
                    path,
                    format!(
                        "frames={} samples={}\n",
                        self.frame_count, self.sample_count
                    ),
                );
            }
        }

        // Closing mid-apply asks first, then closing with unsaved
        // settings asks Save / Don't save / Cancel, so neither a
        // half-applied mode nor unsaved work is lost silently.
        if ctx.input(|i| i.viewport().close_requested()) {
            match close_action(
                self.busy,
                self.settings_dirty(),
                self.close_confirmed,
                self.update_phase.busy(),
                self.update_phase.installing(),
            ) {
                CloseAction::AskBusy => {
                    self.modal = Modal::CloseBusy;
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                CloseAction::AskUnsaved => {
                    self.modal = Modal::CloseUnsaved;
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                CloseAction::BlockUpdate => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.toast(
                        "Update is installing. Wait for it to finish before closing.".into(),
                        false,
                    );
                }
                CloseAction::Allow => {}
            }
        }
        if self.busy {
            // Elapsed timer + progress: gentle repaint, no spin.
            ctx.request_repaint_after(Duration::from_millis(120));
            // Worker timeout warning: the job cannot be killed safely
            // mid-apply, so say plainly that it is taking unusually long
            // instead of leaving a silent spinner.
            let limit = if self.busy_job == "Apply" { 180 } else { 60 };
            if !self.busy_warned
                && self
                    .busy_since
                    .map(|t| t.elapsed() > Duration::from_secs(limit))
                    .unwrap_or(false)
            {
                self.busy_warned = true;
                let msg = format!(
                    "{} is taking longer than expected (over {limit} s). It is still running; do not close the app.",
                    self.busy_job
                );
                self.push_log(msg.clone(), LogLevel::Warn);
                self.toast(msg, false);
            }
        }
        if let Some(toast) = &self.toast {
            if Instant::now() >= toast.until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }

        self.keyboard_nav(ctx);
        self.sidebar(ctx);
        self.status_bar(ctx);
        self.header(ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: PAGE_PAD,
                        right: PAGE_PAD,
                        top: CARD_GAP,
                        bottom: CARD_GAP,
                    }),
            )
            .show(ctx, |ui| {
                match self.tab {
                    // Log and Diagnostics fill the remaining height and own
                    // their scroll area, so there is never a scrollbar inside
                    // a scrollbar.
                    Tab::Log => self.log_page(ui),
                    Tab::Diagnostics => self.diagnostics_page(ui),
                    _ => {
                        // Every other page owns one vertical scroll area with
                        // a reserved scrollbar gutter, so a handle can never
                        // cover a value.
                        let scroll = egui::ScrollArea::vertical()
                            .id_salt(self.tab.id_label())
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            );
                        scroll.show(ui, |ui| {
                            // Reserve the gutter on the right so content never
                            // runs under the scrollbar track. Every page uses
                            // the full width and reflows into grid columns;
                            // only on a truly huge window does content cap,
                            // centred with balanced margins, never a narrow
                            // column in a sea of empty space.
                            // Solid scrollbar already reserves SCROLL_GUTTER inside
                            // available_width; subtracting it again left cards
                            // 16px short of the header/status right edge.
                            let avail = ui.available_width().max(0.0);
                            let target = avail.min(1728.0);
                            let margin = ((avail - target) * 0.5).max(0.0);
                            ui.horizontal(|ui| {
                                ui.add_space(margin);
                                ui.vertical(|ui| {
                                    ui.set_width(target);
                                    match self.tab {
                                        Tab::Dashboard => self.dashboard(ui),
                                        Tab::Scan => self.scan_page(ui),
                                        Tab::Settings => self.settings_page(ui),
                                        Tab::About => self.about_page(ui),
                                        Tab::Log | Tab::Diagnostics => {}
                                    }
                                });
                            });
                            ui.add_space(G4);
                        });
                    }
                }
            });

        self.toast_ui(ctx);
        self.modal_ui(ctx);
        // This frame completed; arm one more so the update
        // confirmation (second frame) always gets its chance even
        // on an otherwise idle window.
        if self.frames_completed < 2 {
            self.frames_completed += 1;
            if !self.update_confirmed {
                ctx.request_repaint();
            }
        }
    }
}

impl App {
    fn already_running_ui(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.base))
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                let card = egui::Rect::from_center_size(full.center(), egui::vec2(420.0, 320.0));
                ui.painter().add(theme::card_shape(card, &p));
                let inner = card.shrink(PAD_CARD * 2.0);
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                c.add_space(G4);
                c.label(theme::icon_rt(icons::POWER, false, 40.0, p.accent_text));
                c.add_space(G3);
                c.label(theme::rt(
                    format!("{APP_NAME} is already running"),
                    F::Sb,
                    20.0,
                    p.text,
                ));
                c.add_space(G2);
                c.label(theme::rt(
                    "Only one copy can run at a time, so modes are never applied twice at once. Use the window that is already open.",
                    F::Reg,
                    13.5,
                    p.dim,
                ));
                c.add_space(G6);
                if theme::button(&mut c, &p, BtnKind::Primary, "Close", 160.0, H_CTRL, true)
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
    }

    /// Single page-switch path for sidebar clicks and keyboard
    /// shortcuts, so first-run and saved-page state stay identical.
    fn save_state_logged(&mut self) {
        if let Err(e) = platform::save_state(&self.state) {
            self.push_log(
                format!("Saved state could not be written: {e}"),
                LogLevel::Warn,
            );
        }
    }

    fn go_to_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if tab != Tab::Scan && self.first_run {
            self.first_run = false;
            self.state.scan_seen = true;
        }
        self.state.tab = tab.id_label().into();
        self.save_state_logged();
    }

    /// One refresh path for F5 and Ctrl+R, matching the Re-scan
    /// buttons: show the Scan page so the progress is visible, then
    /// read the machine again. Reading changes nothing.
    fn refresh_key(&mut self) {
        match refresh_key_action(self.busy, self.detecting, false) {
            RefreshKeyAction::Rescan => {
                if self.tab != Tab::Scan {
                    self.go_to_tab(Tab::Scan);
                }
                self.rescan_async();
            }
            RefreshKeyAction::AlreadyScanning => {
                self.toast("Already scanning this machine.".into(), true)
            }
            RefreshKeyAction::WaitForJob => {
                self.toast("A job is running. Re-scan when it finishes.".into(), false)
            }
            RefreshKeyAction::Ignore => {}
        }
    }

    /// F1 lists every shortcut, Ctrl+1 to Ctrl+6 jump straight to a
    /// page, Ctrl+Tab and Ctrl+Shift+Tab cycle, Ctrl+S saves settings
    /// from any page, Ctrl+F finds in the Live log, F5 and Ctrl+R
    /// re-scan this machine, and plain Esc
    /// there clears the filter term. Never behind a modal, and plain
    /// Ctrl only: Alt or Shift with a digit, S or F is left alone.
    fn keyboard_nav(&mut self, ctx: &egui::Context) {
        if self.modal != Modal::None {
            return;
        }
        let mods = ctx.input(|i| i.modifiers);
        // While typing in a text field, page/rescan/find shortcuts
        // must not fire mid-edit; Ctrl+S save stays global.
        let typing = ctx.wants_keyboard_input();
        if !typing
            && help_key_opens(false, mods.ctrl, mods.alt, mods.shift)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1))
        {
            self.modal = Modal::Shortcuts;
            ctx.request_repaint();
            return;
        }
        if !mods.ctrl
            && !mods.alt
            && !mods.shift
            && esc_clears_log_filter(self.tab, self.log_filter.is_empty(), false)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.log_filter.clear();
            ctx.request_repaint();
            return;
        }
        // Plain F5 only: Ctrl, Alt or Shift with F5 stays with
        // Windows (Ctrl+F5 is its hard-refresh form elsewhere).
        if !typing
            && !mods.ctrl
            && !mods.alt
            && !mods.shift
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5))
        {
            self.refresh_key();
            ctx.request_repaint();
            return;
        }
        if !mods.ctrl || mods.alt {
            return;
        }
        if !typing
            && !mods.shift
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::R))
        {
            self.refresh_key();
            ctx.request_repaint();
            return;
        }
        if !mods.shift && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S)) {
            match save_key_action(
                self.settings_dirty(),
                self.busy || self.update_phase.installing(),
                false,
            ) {
                SaveKeyAction::Save => self.save_settings_ui(),
                SaveKeyAction::AlreadySaved => self.toast("Settings already saved.".into(), true),
                SaveKeyAction::WaitForJob => {
                    self.toast("A job is running. Save when it finishes.".into(), false)
                }
                SaveKeyAction::Ignore => {}
            }
            ctx.request_repaint();
            return;
        }
        if !typing
            && find_key_opens(false, mods.alt, mods.shift)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F))
        {
            if self.tab != Tab::Log {
                self.go_to_tab(Tab::Log);
            }
            self.focus_log_filter = true;
            ctx.request_repaint();
            return;
        }
        if typing {
            return;
        }
        let target = ctx.input_mut(|i| {
            if i.consume_key(
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                egui::Key::Tab,
            ) {
                Some(cycled_tab(self.tab, false))
            } else if i.consume_key(egui::Modifiers::CTRL, egui::Key::Tab) {
                Some(cycled_tab(self.tab, true))
            } else if mods.shift {
                None
            } else {
                [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                ]
                .into_iter()
                .enumerate()
                .find(|(_, key)| i.consume_key(egui::Modifiers::CTRL, *key))
                .and_then(|(n, _)| tab_for_digit(n as u8 + 1))
            }
        });
        if let Some(tab) = target {
            self.go_to_tab(tab);
            ctx.request_repaint();
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        egui::SidePanel::left("sidebar")
            .exact_width(SIDEBAR_W)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin {
                        left: G4,
                        right: G4,
                        top: G5,
                        bottom: G4,
                    }),
            )
            .show(ctx, |ui| {
                // Hairline divider on the sidebar's right edge.
                let full = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(full.right() + G4 - 0.5, full.top() - G5),
                        egui::Pos2::new(full.right() + G4 - 0.5, full.bottom() + G4),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );
                // Brand lockup, left-aligned: icon, name, credit under it.
                let (brand, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 44.0),
                    egui::Sense::hover(),
                );
                let painter = ui.painter();
                // Icon centre x matches nav rows (+22); label x
                // matches nav labels (+44). One axis per column.
                let badge = egui::Rect::from_min_size(
                    brand.min + egui::vec2(6.0, 6.0),
                    egui::vec2(32.0, 32.0),
                );
                painter.image(
                    self.logo.id(),
                    badge,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                let text_x = brand.left() + 44.0;
                theme::paint_left_centered(
                    painter,
                    text_x,
                    brand.top() + 13.0,
                    "AetherMode",
                    theme::font_id(F::Sb, 16.0),
                    p.text,
                );
                theme::paint_left_centered(
                    painter,
                    text_x,
                    brand.top() + 31.0,
                    "by iK4w4",
                    theme::font_id(F::Reg, 11.5),
                    p.faint,
                );
                ui.add_space(G6);

                // Unsaved settings stay visible from every page: a dot
                // on the Settings row until saved, however the user
                // got here. Checked once for the whole sidebar.
                let settings_unsaved = self.settings_dirty();
                for tab in NAV_TABS {
                    let glyph = match tab {
                        Tab::Dashboard => icons::ATOM,
                        Tab::Scan => icons::MAGNIFYING_GLASS,
                        Tab::Settings => icons::GEAR,
                        Tab::Log => icons::SCROLL,
                        Tab::Diagnostics => icons::STETHOSCOPE,
                        Tab::About => icons::INFO,
                    };
                    let unsaved = tab == Tab::Settings && settings_unsaved;
                    let update_waiting = tab == Tab::About
                        && update::update_badge_visible(
                            self.update_release.as_ref().map(|r| r.version.as_str()),
                        );
                    let badge = if unsaved {
                        Some(p.warning)
                    } else if update_waiting {
                        Some(p.accent)
                    } else {
                        None
                    };
                    let badge_text = if unsaved {
                        Some("unsaved changes")
                    } else if update_waiting {
                        Some("update available")
                    } else {
                        None
                    };
                    let resp = theme::nav_row(
                        ui,
                        &p,
                        glyph,
                        tab.title(),
                        self.tab == tab,
                        badge,
                        badge_text,
                    )
                        .on_hover_text(if unsaved {
                            format!(
                                "{} ({}) \u{b7} unsaved changes \u{b7} Ctrl+S saves",
                                tab.title(),
                                tab.shortcut()
                            )
                        } else if update_waiting {
                            format!(
                                "{} ({}) \u{b7} update {} available",
                                tab.title(),
                                tab.shortcut(),
                                self.update_release
                                    .as_ref()
                                    .map(|r| r.version.as_str())
                                    .unwrap_or("")
                            )
                        } else {
                            format!("{} ({})", tab.title(), tab.shortcut())
                        });
                    if resp.clicked() {
                        self.go_to_tab(tab);
                        ui.ctx().request_repaint();
                    }
                    ui.add_space(G1);
                }

                // Footer pinned to the bottom, left-aligned like the brand:
                // credit buttons, theme choice, version.
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    let full_w = ui.available_width();
                    let (vrow, _) =
                        ui.allocate_exact_size(egui::vec2(full_w, 16.0), egui::Sense::hover());
                    theme::paint_left_centered(
                        ui.painter(),
                        vrow.left() + G3,
                        vrow.center().y,
                        &format!("v{APP_VERSION}"),
                        theme::font_id(F::Reg, 11.5),
                        p.faint,
                    );
                    ui.add_space(G1);
                    // Shortcut hint, same left edge and size as the
                    // version under it, so the keys are discoverable
                    // without hovering anything.
                    let (hrow, _) =
                        ui.allocate_exact_size(egui::vec2(full_w, 16.0), egui::Sense::hover());
                    theme::paint_left_centered(
                        ui.painter(),
                        hrow.left() + G3,
                        hrow.center().y,
                        "Ctrl+1-6 pages \u{b7} F1 shortcuts",
                        theme::font_id(F::Reg, 11.5),
                        p.faint,
                    );
                    ui.add_space(G2);
                    // Theme row: three equal buttons spanning the exact
                    // sidebar width, System / Dark / Light. The picked
                    // one is filled; each button is its own focusable
                    // control, so the ring hugs the exact button.
                    let mut picked_theme: Option<ThemePreference> = None;
                    // Exact row first: a bare horizontal inside the
                    // bottom-up footer does not reserve its height, so
                    // the buttons painted over the hint below them.
                    let (trow, _) = ui.allocate_exact_size(
                        egui::vec2(full_w, H_CTRL_SM),
                        egui::Sense::hover(),
                    );
                    let mut tchild = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(trow)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    tchild.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                        let btn_w = (full_w - G2 * 2.0) / 3.0;
                        for pref in ThemePreference::ALL {
                            let hover = match pref {
                                ThemePreference::System => {
                                    "Follow the Windows app mode (Settings > Personalization > Colors)"
                                }
                                ThemePreference::Dark => "Always dark",
                                ThemePreference::Light => "Always light",
                            };
                            if theme::button_choice(
                                    ui,
                                    &p,
                                    pref.title(),
                                    &format!("Theme: {}", pref.title()),
                                    btn_w,
                                    H_CTRL_SM,
                                    !self.update_phase.installing(),
                                    self.theme_pref == pref,
                                )
                                .on_hover_text(hover)
                                .clicked()
                            {
                                picked_theme = Some(pref);
                            }
                        }
                    });
                    if let Some(pref) = picked_theme {
                        self.set_theme_pref(pref);
                    }
                    ui.add_space(G3);
                    let (crow, _) =
                        ui.allocate_exact_size(egui::vec2(full_w, 32.0), egui::Sense::hover());
                    let btn = 32.0;
                    for (i, (glyph, label, hover, url)) in [
                        (
                            icons::GITHUB_LOGO,
                            "GitHub iK4w4",
                            "GitHub iK4w4\nhttps://github.com/iK4w4",
                            "https://github.com/iK4w4",
                        ),
                        (
                            icons::PAPER_PLANE_TILT,
                            "Telegram @AskKawaBot",
                            "Telegram @AskKawaBot\nhttps://t.me/AskKawaBot",
                            "https://t.me/AskKawaBot",
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let rect = egui::Rect::from_min_size(
                            egui::Pos2::new(crow.left() + 6.0 + i as f32 * (btn + G2), crow.top()),
                            egui::vec2(btn, btn),
                        );
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        let resp =
                            theme::icon_button(
                                &mut child,
                                &p,
                                BtnKind::Ghost,
                                glyph,
                                label,
                                btn,
                                true,
                            )
                                .on_hover_text(hover);
                        if resp.clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                    }
                });
            });
    }

    fn header(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        egui::TopBottomPanel::top("header")
            .exact_height(H_HEADER)
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: G6,
                        // Right edge aligns with the cards: content margin
                        // plus the reserved scrollbar gutter.
                        right: G6 + theme::SCROLL_GUTTER,
                        top: G2,
                        bottom: G2,
                    }),
            )
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                theme::paint_left_centered(
                    ui.painter(),
                    full.left(),
                    full.center().y,
                    self.tab.title(),
                    theme::font_id(F::Sb, 24.0),
                    p.text,
                );
                // Flat chips, right-aligned: machine + power, admin,
                // verified. Laid out right-to-left so the verified chip
                // keeps the right edge and lesser chips drop first when
                // the window is narrow. Title keeps 200 px clear.
                let title_w = theme::text_width(ui, self.tab.title(), theme::font_id(F::Sb, 24.0));
                let mut right = full.right();
                let mut place = |_ui: &mut egui::Ui, w: f32| -> Option<egui::Rect> {
                    if right - w < full.left() + title_w + G6 {
                        return None;
                    }
                    let rect = egui::Rect::from_min_size(
                        egui::Pos2::new(right - w, full.center().y - H_CHIP * 0.5),
                        egui::vec2(w, H_CHIP),
                    );
                    right -= w + G2;
                    Some(rect)
                };
                let chip_w = |ui: &egui::Ui, glyph: Option<&str>, text: &str| -> f32 {
                    let font = theme::font_id(F::Med, 12.0);
                    let tw = theme::text_width(ui, text, font);
                    let gw = glyph
                        .map(|g| theme::text_width(ui, g, theme::icon_font(14.0)) + G2)
                        .unwrap_or(0.0);
                    tw + gw + G3 * 2.0
                };
                // Verified chip, only when a report really exists.
                // Colour and words follow the claim as it stands:
                // drift or a rollback since the apply retire green.
                if let Some(r) = &self.last_report {
                    if r.verify_checked > 0 {
                        let (text, tone) = verified_claim(Some(r), drift_bad_count(&self.drift));
                        let w = chip_w(ui, None, &text);
                        if let Some(rect) = place(ui, w) {
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            theme::chip_tone(&mut child, &p, None, &text, claim_color(&p, tone));
                        }
                    }
                }
                match &self.hw {
                    Some(hw) => {
                        let admin = if hw.elevated {
                            "Admin: Yes"
                        } else {
                            "Admin: No"
                        };
                        let w = chip_w(ui, None, admin);
                        if let Some(rect) = place(ui, w) {
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            theme::chip(&mut child, &p, None, admin);
                        }
                        let power = match (hw.on_ac, hw.battery_percent) {
                            (Some(true), Some(b)) => format!("AC {b}%"),
                            (Some(true), None) => "AC".to_string(),
                            (Some(false), Some(b)) => format!("Battery {b}%"),
                            (Some(false), None) => "Battery".to_string(),
                            (None, Some(b)) => format!("{b}%"),
                            (None, None) => "Power unknown".to_string(),
                        };
                        let machine = format!("{} \u{00b7} {}", hw.machine_kind().label(), power);
                        let w = chip_w(ui, None, &machine);
                        if let Some(rect) = place(ui, w) {
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            theme::chip(&mut child, &p, None, &machine);
                        }
                    }
                    None => {
                        let w = chip_w(ui, None, "Scanning...");
                        if let Some(rect) = place(ui, w) {
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            theme::chip(&mut child, &p, None, "Scanning...");
                        }
                    }
                }
            });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        egui::TopBottomPanel::bottom("status-bar")
            .exact_height(H_STATUS)
            .frame(
                egui::Frame::none()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin {
                        left: G6,
                        right: G6 + theme::SCROLL_GUTTER,
                        top: G1,
                        bottom: G1,
                    }),
            )
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [
                        egui::Pos2::new(full.left() - G6, full.top() - G1 + 0.5),
                        egui::Pos2::new(
                            full.right() + G6 + theme::SCROLL_GUTTER,
                            full.top() - G1 + 0.5,
                        ),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );
                let (dot, text) = if self.busy {
                    (p.accent, self.progress_label.clone())
                } else if self.update_phase.busy() {
                    (
                        p.accent,
                        self.update_phase.label(
                            self.update_release.as_ref().map(|r| r.version.as_str()),
                        ),
                    )
                } else if matches!(self.update_phase, UpdatePhase::Failed(_)) {
                    (
                        p.danger,
                        self.update_phase.label(
                            self.update_release.as_ref().map(|r| r.version.as_str()),
                        ),
                    )
                } else if self.update_banner_shows() {
                    (
                        p.accent,
                        format!(
                            "Update {} available \u{b7} you have {APP_VERSION}. Install from the banner or About.",
                            self.update_release
                                .as_ref()
                                .map(|r| r.version.as_str())
                                .unwrap_or("")
                        ),
                    )
                } else if let Some(t) = &self.toast {
                    (if t.ok { p.success } else { p.danger }, t.text.clone())
                } else if self.detecting {
                    (p.accent, "Scanning this machine...".to_string())
                } else {
                    (
                        if self.hw.is_some() { p.success } else { p.danger },
                        ready_status_text(
                            self.current,
                            self.hw.as_ref().map(|h| h.active_plan.as_str()),
                            self.hw.as_ref().map(|h| h.elevated),
                        ),
                    )
                };
                let painter = ui.painter();
                painter.circle_filled(
                    egui::Pos2::new(full.left() + 5.0, full.center().y),
                    4.0,
                    dot,
                );
                let text_rect = egui::Rect::from_min_max(
                    egui::Pos2::new(full.left() + G3 + 4.0, full.top()),
                    egui::Pos2::new(full.right() - 60.0, full.bottom()),
                );
                theme::paint_elided(
                    painter,
                    text_rect,
                    &text,
                    theme::font_id(F::Reg, 12.0),
                    p.dim,
                    false,
                );
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_max(
                        egui::Pos2::new(full.right() - 56.0, full.top()),
                        egui::Pos2::new(full.right(), full.bottom()),
                    ),
                    &format!("v{APP_VERSION}"),
                    theme::font_id(F::Reg, 12.0),
                    p.faint,
                    true,
                );
            });
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        let p = self.pal;
        let (glyph, color) = if toast.ok {
            (icons::CHECK_CIRCLE, p.success)
        } else {
            (icons::WARNING_CIRCLE, p.danger)
        };
        let text = truncate(&toast.text, 90);
        let font = theme::font_id(F::Med, 13.0);
        let tw = ctx.fonts(|f| {
            f.layout_no_wrap(text.clone(), font.clone(), p.text)
                .size()
                .x
        });
        // Cap to the central area the toast centres in: at a narrow
        // window with large text a 520 px toast painted past the
        // window's right edge.
        let max_w = (ctx.screen_rect().width() - SIDEBAR_W - G4 * 2.0).max(160.0);
        let w = (tw + 16.0 + G2 + G4 * 2.0).min(520.0).min(max_w);
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Foreground)
            .anchor(
                egui::Align2::CENTER_BOTTOM,
                egui::vec2(SIDEBAR_W / 2.0, -(H_STATUS + G4)),
            )
            .interactable(false)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 44.0), egui::Sense::hover());
                let painter = ui.painter();
                theme::raised_surface(painter, rect, R_CARD, &p, p.card, p.border_strong, 0.0);
                theme::paint_centered(
                    painter,
                    egui::Pos2::new(rect.left() + G4 + 8.0, rect.center().y),
                    glyph,
                    theme::icon_font(17.0),
                    color,
                );
                let text_rect = egui::Rect::from_min_max(
                    egui::Pos2::new(rect.left() + G4 + 16.0 + G2, rect.top()),
                    egui::Pos2::new(rect.right() - G4, rect.bottom()),
                );
                theme::paint_elided(painter, text_rect, &text, font, p.text, false);
            });
    }

    fn modal_ui(&mut self, ctx: &egui::Context) {
        let update_busy = self.update_phase.busy();
        let stale = match self.modal {
            Modal::MaxOnBattery => {
                self.busy
                    || update_busy
                    || !self
                        .hw
                        .as_ref()
                        .map(|h| {
                            maximum_on_battery_confirm_needed(
                                h.on_ac,
                                h.machine_kind().is_portable(),
                            )
                        })
                        .unwrap_or(false)
            }
            Modal::Rollback => self.busy || update_busy || !self.has_backup(),
            Modal::Reset | Modal::ReloadSettings => self.busy || update_busy,
            Modal::CloseBusy => (!self.busy && !update_busy) || self.update_phase.installing(),
            Modal::CloseUnsaved => self.busy || !self.settings_dirty(),
            Modal::RestartApp => self.busy || update_busy || self.restart_target.is_none(),
            Modal::Shortcuts => false,
            Modal::None => false,
        };
        if stale {
            self.modal = Modal::None;
        }
        if self.modal == Modal::None {
            self.modal_focused = None;
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.modal = Modal::None;
            self.modal_focused = None;
            return;
        }
        let p = self.pal;
        // Dim blocker first, dialog window after it, both in the foreground
        // order: the blocker eats background clicks, never dialog clicks.
        egui::Area::new(egui::Id::new("modal-blocker"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(0.0, 0.0))
            .show(ctx, |ui| {
                let rect = ctx.screen_rect();
                let (_, _) = ui.allocate_exact_size(rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, egui::Color32::from_black_alpha(150));
            });
        let (title, body, confirm_label, confirm_kind) = match self.modal {
            Modal::Rollback => (
                "Roll back last apply?",
                "The previous power plan, registry values and display rate from the backup snapshot will be restored.".to_string(),
                "Roll back",
                BtnKind::DangerFilled,
            ),
            Modal::Reset => (
                "Reset settings to defaults?",
                "All rules return to the safe defaults and are saved. Your current settings are backed up first.".to_string(),
                "Reset settings",
                BtnKind::DangerFilled,
            ),
            Modal::MaxOnBattery => {
                let hw = self.hw.as_ref();
                let (title, body) =
                    max_on_battery_dialog(hw.map(|h| h.on_ac).unwrap_or(None));
                let mut body = body.to_string();
                if let Some(h) = hw {
                    let runtime = battery_runtime_minutes(
                        h.battery_percent,
                        h.battery_full_mwh,
                        h.discharge_watts,
                    );
                    if let Some(note) = max_on_battery_charge_note(
                        h.battery_percent,
                        runtime,
                        self.cfg.low_battery_warning_percent,
                        h.discharge_watts,
                        h.battery_full_mwh,
                    ) {
                        body.push_str(&note);
                    } else if let Some(note) =
                        max_on_battery_unread_charge_note(h.has_battery)
                    {
                        // Charge unread: the percent note is None, so
                        // without this the dialog shows no charge
                        // information at all and Maximum is confirmed
                        // blind — the battery may be nearly dead.
                        body.push_str(note);
                    }
                    if let Some(note) = max_on_battery_health_note(
                        h.battery_percent,
                        h.battery_health,
                    ) {
                        // A worn battery makes the percent in the
                        // charge note misleading: 62% of a 55%-health
                        // battery is only ~34% of a new one, so the
                        // user judging time left by percent alone
                        // overestimates it.
                        body.push_str(&note);
                    }
                    if let Some(note) = max_on_battery_hibernate_note(
                        h.hibernate_enabled,
                        h.hiberfile_reduced,
                    ) {
                        // The rescue that saves open work at 5% is
                        // provably absent: confirming Maximum — the
                        // fastest drain — without knowing that risks
                        // a hard power-off with unsaved work lost.
                        body.push_str(note);
                    }
                }
                (
                    title,
                    body,
                    "Apply Maximum anyway",
                    BtnKind::Primary,
                )
            }
            Modal::CloseBusy if !self.busy && self.update_phase.busy() => (
                "Update still running",
                format!(
                    "An update is downloading right now. Closing now cancels it; nothing is installed until the download verifies. Wait for it to finish, or close anyway.{}",
                    if self.settings_dirty() {
                        " Any unsaved settings edits will be saved before closing; if saving fails, the app stays open."
                    } else {
                        ""
                    }
                ),
                "Close anyway",
                BtnKind::DangerFilled,
            ),
            Modal::CloseBusy => (
                "Apply still running",
                format!(
                    "A mode is being applied right now. Closing now can leave settings half-applied. Wait for it to finish, or close anyway.{}",
                    if self.settings_dirty() {
                        " Any unsaved settings edits will be saved before closing; if saving fails, the app stays open."
                    } else {
                        ""
                    }
                ),
                "Close anyway",
                BtnKind::DangerFilled,
            ),
            Modal::CloseUnsaved => (
                "Save settings before closing?",
                "You have unsaved settings changes. Save keeps them, Don't save throws them away, and Cancel keeps the app open.".to_string(),
                "Save",
                BtnKind::Primary,
            ),
            Modal::ReloadSettings => (
                "Reload settings from file?",
                "You have unsaved changes. Reloading from the file discards them.".to_string(),
                "Reload and discard",
                BtnKind::DangerFilled,
            ),
            Modal::RestartApp => (
                "Restart this app?",
                format!(
                    "{1} will be asked to close, then launched again{0}. Save prompts still appear; nothing is force-closed. Save your work first.",
                    if self.cfg.apply_gpu_preferences {
                        " so the GPU choice takes effect"
                    } else {
                        " (GPU preferences are turned off in Policies, so no GPU choice is written)"
                    },
                    self.restart_target
                        .as_deref()
                        .map(|p| GpuApp {
                            path: p.to_string(),
                            preference: 0
                        }
                        .display_name())
                        .unwrap_or_else(|| "The app".into())
                ),
                "Restart app",
                BtnKind::Primary,
            ),
            Modal::Shortcuts => (
                "Keyboard shortcuts",
                String::new(),
                "Close",
                BtnKind::Primary,
            ),
            Modal::None => unreachable!(),
        };
        let mut close_modal = false;
        let mut confirmed = false;
        let mut discard_close = false;
        let tab_press = self.modal_tab.take();
        // Width is fixed, height follows the body. fixed_size(420, 0) would
        // set max_size.y = 0, and the window's inner rect is clamped to that,
        // clipping the dialog body on its first frame.
        egui::Window::new(title)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .frame(
                egui::Frame::none()
                    .fill(p.card)
                    .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                    .rounding(R_CARD)
                    .inner_margin(egui::Margin::same(G5))
                    .shadow(egui::epaint::Shadow::NONE),
            )
            .min_width(440.0)
            .max_width(440.0)
            .show(ctx, |ui| {
                ui.set_width(440.0 - G5 * 2.0);
                ui.label(theme::rt(title, F::Sb, 16.0, p.text));
                ui.add_space(G2);
                // A short window with large text made the shortcut
                // list (and long confirm bodies) taller than the
                // screen, pushing the buttons off it. Cap the body
                // and scroll it only when it would overflow; at
                // normal sizes nothing changes.
                let body_max =
                    (ctx.screen_rect().height() - G5 * 2.0 - 28.0 - G5 - H_CTRL - G4).max(80.0);
                let inner_w = 440.0 - G5 * 2.0;
                let body_h = if self.modal == Modal::Shortcuts {
                    shortcut_help_rows()
                        .iter()
                        .map(|(key, action)| {
                            let kh =
                                theme::wrapped_height(ui, key, theme::font_id(F::Sb, 13.5), 140.0);
                            let ah = theme::wrapped_height(
                                ui,
                                action,
                                theme::font_id(F::Reg, 13.5),
                                inner_w - 140.0 - G3,
                            );
                            kh.max(ah) + G2
                        })
                        .sum::<f32>()
                } else {
                    theme::wrapped_height(ui, &body, theme::font_id(F::Reg, 13.5), inner_w)
                };
                let body_ui = |ui: &mut egui::Ui| {
                    if self.modal == Modal::Shortcuts {
                        // Two exact columns: keys left, what they do right,
                        // same left edges on every row.
                        for (key, action) in shortcut_help_rows().iter().copied() {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(G3, 0.0);
                                ui.vertical(|ui| {
                                    ui.set_width(140.0);
                                    ui.label(theme::rt(key, F::Sb, 13.5, p.text));
                                });
                                ui.vertical(|ui| {
                                    ui.set_width(440.0 - G5 * 2.0 - 140.0 - G3);
                                    ui.label(theme::rt(action, F::Reg, 13.5, p.dim));
                                });
                            });
                            ui.add_space(G2);
                        }
                    } else {
                        ui.add(
                            egui::Label::new(theme::rt(body.clone(), F::Reg, 13.5, p.dim))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    }
                };
                if body_h > body_max {
                    egui::ScrollArea::vertical()
                        .max_height(body_max)
                        .show(ui, |ui| {
                            ui.set_width(inner_w);
                            body_ui(ui);
                        });
                } else {
                    body_ui(ui);
                }
                ui.add_space(G5);
                ui.horizontal(|ui| {
                    // Explicit gaps only: default item spacing would
                    // push the three-button row past the inner width.
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if self.modal == Modal::Shortcuts {
                        // Nothing to confirm: one Close button, focused
                        // on open, Esc closes too.
                        let close =
                            theme::button(ui, &p, confirm_kind, confirm_label, 0.0, H_CTRL, true);
                        lock_modal_focus(ctx, &close);
                        if self.modal_focused != Some(self.modal) {
                            close.request_focus();
                            self.modal_focused = Some(self.modal);
                        }
                        if close.clicked() {
                            close_modal = true;
                        }
                        // Tab trap: one button, focus stays on it.
                        if tab_press.is_some() {
                            close.request_focus();
                        }
                        return;
                    }
                    if self.modal == Modal::CloseUnsaved {
                        // Windows order for this decision: Save,
                        // Don't save, Cancel. Cancel is focused on
                        // open, so Enter never saves or discards by
                        // accident; Esc cancels too. Tab cycles all
                        // three and stays inside the dialog.
                        let save = theme::button(
                            ui,
                            &p,
                            confirm_kind,
                            confirm_label,
                            CLOSE_UNSAVED_BUTTONS[0],
                            H_CTRL,
                            true,
                        );
                        if save.clicked() {
                            confirmed = true;
                            close_modal = true;
                        }
                        ui.add_space(G2);
                        let discard = theme::button(
                            ui,
                            &p,
                            BtnKind::Secondary,
                            "Don't save",
                            CLOSE_UNSAVED_BUTTONS[1],
                            H_CTRL,
                            true,
                        );
                        if discard.clicked() {
                            discard_close = true;
                            close_modal = true;
                        }
                        ui.add_space(G2);
                        let cancel = theme::button(
                            ui,
                            &p,
                            BtnKind::Secondary,
                            "Cancel",
                            CLOSE_UNSAVED_BUTTONS[2],
                            H_CTRL,
                            true,
                        );
                        lock_modal_focus(ctx, &save);
                        lock_modal_focus(ctx, &discard);
                        lock_modal_focus(ctx, &cancel);
                        if self.modal_focused != Some(self.modal) {
                            cancel.request_focus();
                            self.modal_focused = Some(self.modal);
                        }
                        if cancel.clicked() {
                            close_modal = true;
                        }
                        if let Some(shift) = tab_press {
                            let focused = if save.has_focus() {
                                Some(0)
                            } else if discard.has_focus() {
                                Some(1)
                            } else if cancel.has_focus() {
                                Some(2)
                            } else {
                                None
                            };
                            match modal_tab_target(focused, 3, shift) {
                                0 => save.request_focus(),
                                1 => discard.request_focus(),
                                _ => cancel.request_focus(),
                            }
                        }
                        return;
                    }
                    // Cancel first in reading order and focused on open, so
                    // Enter never confirms by accident. Tab stays trapped
                    // between the two buttons.
                    let cancel =
                        theme::button(ui, &p, BtnKind::Secondary, "Cancel", 0.0, H_CTRL, true);
                    if self.modal_focused != Some(self.modal) {
                        cancel.request_focus();
                        self.modal_focused = Some(self.modal);
                    }
                    if cancel.clicked() {
                        close_modal = true;
                    }
                    ui.add_space(G2);
                    let confirm =
                        theme::button(ui, &p, confirm_kind, confirm_label, 0.0, H_CTRL, true);
                    lock_modal_focus(ctx, &cancel);
                    lock_modal_focus(ctx, &confirm);
                    if confirm.clicked() {
                        confirmed = true;
                        close_modal = true;
                    }
                    if let Some(shift) = tab_press {
                        let focused = if cancel.has_focus() {
                            Some(0)
                        } else if confirm.has_focus() {
                            Some(1)
                        } else {
                            None
                        };
                        if modal_tab_target(focused, 2, shift) == 0 {
                            cancel.request_focus();
                        } else {
                            confirm.request_focus();
                        }
                    }
                });
            });
        if close_modal {
            let modal = self.modal;
            self.modal = Modal::None;
            if discard_close {
                self.close_confirmed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if confirmed {
                match modal {
                    Modal::Rollback => self.rollback_async(),
                    Modal::Reset => {
                        // A misclicked Reset must not destroy the only
                        // copy of the user's settings, and the backup
                        // must hold the settings as they stand on
                        // screen: backing up the disk file alone
                        // silently threw unsaved edits away. So save
                        // the current settings first (a save failure
                        // aborts, nothing reset), back that file up
                        // (a backup failure aborts), then reset. A
                        // reset save failure puts the previous
                        // settings back on screen instead of leaving
                        // unsaved defaults over the old file.
                        match self.save_settings() {
                            Err(e) => self.toast(
                                format!(
                                    "Reset aborted: current settings could not be saved for backup: {e}"
                                ),
                                false,
                            ),
                            Ok(_) => {
                                let previous = self.cfg.clone();
                                match platform::backup_config() {
                                    Err(e) => {
                                        self.toast(format!("Reset aborted: {e}"), false)
                                    }
                                    Ok(backup) => {
                                        self.cfg = Config::default();
                                        self.useful_text =
                                            list_to_text(&self.cfg.useful_startup_apps);
                                        self.junk_text =
                                            list_to_text(&self.cfg.junk_startup_apps);
                                        self.gpu_text =
                                            list_to_text(&self.cfg.high_performance_gpu_apps);
                                        match self.save_settings() {
                                            Ok(_) => {
                                                let msg = match &backup {
                                                    Some(path) => format!(
                                                        "Settings reset to safe defaults. Previous settings backed up to {}.",
                                                        path.display()
                                                    ),
                                                    None => {
                                                        "Settings reset to safe defaults.".into()
                                                    }
                                                };
                                                self.push_log(msg, LogLevel::Ok);
                                                self.toast(
                                                    "Settings reset to defaults.".into(),
                                                    true,
                                                );
                                            }
                                            Err(e) => {
                                                self.cfg = previous;
                                                self.useful_text =
                                                    list_to_text(&self.cfg.useful_startup_apps);
                                                self.junk_text =
                                                    list_to_text(&self.cfg.junk_startup_apps);
                                                self.gpu_text = list_to_text(
                                                    &self.cfg.high_performance_gpu_apps,
                                                );
                                                self.toast(
                                                    format!(
                                                        "Reset could not be saved: {e}. Your previous settings are back on screen."
                                                    ),
                                                    false,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Modal::ReloadSettings => self.reload_settings_from_file(),
                    Modal::MaxOnBattery => self.apply(Mode::Maximum),
                    Modal::CloseBusy => {
                        if self.update_phase.installing() {
                            self.toast(
                                "Update is installing. Wait for it to finish before closing."
                                    .into(),
                                false,
                            );
                        } else if self.save_before_exit() {
                            // Unsaved edits are saved, never silently
                            // discarded by the busy-close path; a
                            // failed save keeps the app open.
                            self.close_confirmed = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    Modal::CloseUnsaved => {
                        // A failed save keeps the app open with the
                        // changes still unsaved, never closes on them.
                        if self.save_before_exit() {
                            self.close_confirmed = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    Modal::RestartApp => {
                        if let Some(path) = self.restart_target.take() {
                            self.restart_gpu_app(path);
                        }
                    }
                    Modal::Shortcuts | Modal::None => {}
                }
            }
        }
    }
}

// ---------------------------------------------------------------- dashboard
impl App {
    /// Three-step first-apply guide, shown on Scan and Dashboard until
    /// a mode is applied and verified or the user hides it. One card,
    /// three equal step cells, the current step filled, finished steps
    /// checked, the rest plain. Nothing here blocks the page: every
    /// control under it works exactly as it does without the guide.
    fn first_apply_guide(&mut self, ui: &mut egui::Ui) {
        let Some(current) = guide_current_step(self.tab, self.target_picked) else {
            return;
        };
        if !guide_visible(
            self.state.guide_done,
            self.state.last_mode.as_deref(),
            self.guide_reshown,
        ) {
            return;
        }
        let p = self.pal;
        theme::card(ui, &p, |ui| {
            theme::card_title(
                ui,
                &p,
                icons::POWER,
                "Three quick steps",
                "Nothing changes until you press Apply. A backup is taken first.",
            );
            ui.add_space(G3);
            let width = ui.available_width();
            let cell_w = guide_step_width(width);
            let (row, _) = ui.allocate_exact_size(egui::vec2(width, H_CTRL), egui::Sense::hover());
            let painter = ui.painter();
            for (i, label) in GUIDE_STEPS.into_iter().enumerate() {
                let cell = egui::Rect::from_min_size(
                    egui::Pos2::new(row.left() + i as f32 * (cell_w + G2), row.top()),
                    egui::vec2(cell_w, H_CTRL),
                );
                let (fill, border, fg) = if i == current {
                    (p.selected_bg, p.accent, p.text)
                } else if i < current {
                    (p.inset, p.border, p.dim)
                } else {
                    (p.inset, p.border, p.faint)
                };
                painter.rect_filled(cell, R_CTRL, fill);
                painter.rect_stroke(cell, R_CTRL, Stroke::new(1.0_f32, border));
                // Number badge, or a check once the step is behind the
                // user, dead-centred on the cell line; the label starts
                // on one shared column in all three cells.
                let badge_c = egui::Pos2::new(cell.left() + G3 + 10.0, cell.center().y);
                if i < current {
                    theme::paint_centered(
                        painter,
                        badge_c,
                        icons::CHECK_CIRCLE,
                        theme::icon_font(20.0),
                        p.success,
                    );
                } else {
                    painter.circle_filled(
                        badge_c,
                        10.0,
                        if i == current { p.accent } else { p.raised },
                    );
                    theme::paint_centered(
                        painter,
                        badge_c,
                        &(i + 1).to_string(),
                        theme::font_id(F::Sb, 12.0),
                        if i == current { p.on_accent } else { p.dim },
                    );
                }
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_max(
                        egui::Pos2::new(cell.left() + G3 + 20.0 + G2, cell.top()),
                        egui::Pos2::new(cell.right() - G3, cell.bottom()),
                    ),
                    label,
                    theme::font_id(F::Med, 13.0),
                    fg,
                    false,
                );
            }
            ui.add_space(G3);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                // Exact label column: row width minus the Hide guide
                // button (its measured label plus button padding)
                // and one gap, so the sentence wraps inside its
                // column instead of running under the button.
                let hide_w = (theme::text_width(ui, "Hide guide", theme::font_id(F::Med, 13.0))
                    + G3 * 2.0)
                    .max(H_CTRL);
                let label_w = (ui.available_width() - hide_w - G2).max(0.0);
                ui.vertical(|ui| {
                    ui.set_width(label_w);
                    ui.label(theme::rt(
                        match current {
                            0 => "Step 1 of 3: check this scan, then continue to the Dashboard.",
                            1 => "Steps 2 and 3 of 3: pick a mode card below, then press Apply.",
                            _ => "Step 3 of 3: press Apply below — a backup is taken first, then the result is checked.",
                        },
                        F::Reg,
                        13.0,
                        p.dim,
                    ));
                });
                ui.add_space(G2);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::button(ui, &p, BtnKind::Ghost, "Hide guide", 0.0, H_CTRL_SM, true)
                        .clicked()
                    {
                        self.state.guide_done = true;
                        self.guide_reshown = false;
                        self.save_state_logged();
                    }
                });
            });
        });
        ui.add_space(G4);
    }

    /// Machine scan, remade for skimming: hero summary, hardware tile grid,
    /// Maximum vs Efficient in two plain columns, plan and app chips.
    /// Full width at every window size; nothing is a paragraph wall.
    fn scan_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let scanning = self.detecting && self.hw.is_none();
        let width = ui.available_width();
        self.first_apply_guide(ui);

        let Some(hw) = &self.hw else {
            theme::card(ui, &p, |ui| {
                theme::card_title(
                    ui,
                    &p,
                    icons::MAGNIFYING_GLASS,
                    if scanning {
                        "Scanning this machine"
                    } else {
                        "Scan did not finish"
                    },
                    if scanning {
                        "Chassis, CPU, GPU, memory, display, battery, plans and apps."
                    } else {
                        "Press Re-scan to try again. Nothing was changed."
                    },
                );
                if scanning {
                    ui.add_space(G3);
                    ui.horizontal(|ui| {
                        theme::spinner(ui, &p, 18.0, self.reduced_motion);
                        ui.add_space(G2);
                        ui.label(theme::rt("Reading hardware...", F::Med, 14.0, p.dim));
                    });
                }
            });
            ui.add_space(G4);
            self.scan_buttons(ui, false);
            return;
        };

        let kind = hw.machine_kind();
        let class_glyph = match kind {
            ChassisKind::Desktop => icons::DESKTOP_TOWER,
            ChassisKind::Handheld => icons::GAME_CONTROLLER,
            _ => icons::LAPTOP,
        };
        let featured = featured_gpu_with_display(&hw.gpus, &hw.display_gpus);
        let gpu_short = featured
            .as_deref()
            .map(short_gpu_name)
            .unwrap_or_else(|| "Unknown GPU".into());
        let gpu_state_now = gpu_state(kind, &hw.gpus, &hw.display_gpus, &self.sensors);
        let gpu_state_word = match gpu_state_now {
            GpuState::Active | GpuState::Integrated => "Active",
            GpuState::NotMeasured => "Not measured",
            GpuState::None => "Unknown",
        };

        // ---- Hero: big machine name, class chip, key stat chips.
        theme::card(ui, &p, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                ui.label(theme::rt(
                    if self.first_run {
                        "FIRST-LAUNCH SCAN"
                    } else {
                        "MACHINE SCAN"
                    },
                    F::Sb,
                    12.0,
                    p.accent_text,
                ));
                theme::chip_tone(ui, &p, Some(class_glyph), kind.label(), p.accent_text);
                if hw.elevated {
                    theme::chip_tone(ui, &p, Some(icons::SHIELD_CHECK), "Admin", p.success);
                } else {
                    theme::chip_tone(ui, &p, Some(icons::SHIELD_WARNING), "Not admin", p.warning);
                }
            });
            ui.add_space(G2);
            ui.label(theme::rt(
                short_machine_name(&hw.manufacturer, &hw.model),
                F::Sb,
                30.0,
                p.text,
            ));
            ui.add_space(G1);
            ui.label(theme::rt(
                match kind {
                    ChassisKind::Desktop => {
                        "Desktop. Battery, lid and brightness settings are skipped."
                    }
                    ChassisKind::Laptop => "Laptop. Battery, lid and brightness settings apply.",
                    ChassisKind::Handheld => {
                        "Handheld. The full setting table is kept and labelled."
                    }
                    ChassisKind::Unknown => {
                        "Chassis unknown. Safe fallback: full table, honestly labelled."
                    }
                },
                F::Reg,
                14.0,
                p.dim,
            ));
            ui.add_space(G3);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                theme::chip_tone(ui, &p, Some(icons::CPU), &short_cpu_name(&hw.cpu), p.text);
                theme::chip_tone(
                    ui,
                    &p,
                    Some(icons::GRAPHICS_CARD),
                    &format!("{gpu_short} · {gpu_state_word}"),
                    p.text,
                );
                if hw.ram_total_gb > 0 {
                    theme::chip_tone(
                        ui,
                        &p,
                        Some(icons::MEMORY),
                        &format!("{} GB RAM", hw.ram_total_gb),
                        p.text,
                    );
                }
                if hw.display_current_hz > 0 {
                    theme::chip_tone(
                        ui,
                        &p,
                        Some(icons::MONITOR),
                        &format!("{} Hz", hw.display_current_hz),
                        p.text,
                    );
                }
                theme::chip_tone(ui, &p, Some(icons::FAN), &self.fan_label(), p.success);
            });
            ui.add_space(G4);
            ui.separator();
            ui.add_space(G3);
            let stats: [(String, &str); 4] = [
                (hw.logical_processors.to_string(), "logical processors"),
                (
                    if hw.ram_total_gb > 0 {
                        format!("{} GB", hw.ram_total_gb)
                    } else {
                        "Unknown".into()
                    },
                    "memory",
                ),
                (
                    hw.display_rates_hz
                        .iter()
                        .max()
                        .map(|hz| format!("{hz} Hz"))
                        .unwrap_or_else(|| "Unknown".into()),
                    "display maximum",
                ),
                (hw.discovered_apps.len().to_string(), "apps found"),
            ];
            ui.horizontal_top(|ui| {
                let col_w = (ui.available_width() - G2 * 3.0) / 4.0;
                for (value, label) in &stats {
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        ui.label(theme::rt(value, F::Sb, 26.0, p.text));
                        ui.label(theme::rt(*label, F::Reg, 12.5, p.dim));
                    });
                }
            });
        });

        // ---- Hardware tile grid.
        ui.add_space(G5);
        section_head(ui, &p, "Hardware", "What was found on this machine.");
        ui.add_space(G3);
        let real = real_gpus(&hw.gpus);
        let gpu_detail = if real.len() > 1 {
            // Remove only the first featured occurrence: a second
            // identical card is still another adapter.
            let mut skipped_featured = false;
            let others: Vec<String> = real
                .iter()
                .filter(|g| {
                    if !skipped_featured && Some(*g) == featured.as_ref() {
                        skipped_featured = true;
                        false
                    } else {
                        true
                    }
                })
                .map(|g| short_gpu_name(g))
                .collect();
            format!("{gpu_state_word} · plus {}", others.join(", "))
        } else if gpu_state_now == GpuState::Active {
            "Active · driving display".into()
        } else {
            gpu_state_word.to_string()
        };
        let (os_big, os_detail) = split_os_build(&hw.os_build);
        let mut rates: Vec<u32> = hw.display_rates_hz.clone();
        rates.sort_unstable();
        rates.dedup();
        let tiles = vec![
            Tile {
                glyph: icons::CPU,
                label: "CPU",
                value: short_cpu_name(&hw.cpu),
                detail: format!(
                    "{} · {} logical · {}",
                    match (hw.cpu_cores, hw.cpu_perf_cores, hw.cpu_eff_cores) {
                        (Some(c), Some(pf), Some(ef)) => format!("{c} cores ({pf}P+{ef}E)"),
                        (Some(c), _, _) => format!("{c} cores"),
                        _ => "cores unknown".into(),
                    },
                    hw.logical_processors,
                    if hw.cpu_vendor == CpuVendor::Unknown {
                        cpu_vendor(&hw.cpu).label()
                    } else {
                        hw.cpu_vendor.label()
                    }
                ),
                warn: None,
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::GRAPHICS_CARD,
                label: "GPU",
                value: gpu_short.clone(),
                detail: gpu_detail,
                warn: None,
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::MEMORY,
                label: "RAM",
                value: if hw.ram_total_gb > 0 {
                    format!("{} GB", hw.ram_total_gb)
                } else {
                    "Unknown".into()
                },
                detail: format!(
                    "{} stick{}{}{}{}{}",
                    hw.ram_sticks,
                    if hw.ram_sticks == 1 { "" } else { "s" },
                    if hw.ram_type.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", hw.ram_type)
                    },
                    hw.ram_channels
                        .map(|c| match c {
                            1 => " · single-channel".to_string(),
                            2 => " · dual-channel".to_string(),
                            _ => format!(" · {c} channels"),
                        })
                        .unwrap_or_default(),
                    if hw.ram_speed_mhz > 0 {
                        format!(" · {} MHz", hw.ram_speed_mhz)
                    } else {
                        String::new()
                    },
                    match (hw.commit_used_bytes, hw.commit_limit_bytes) {
                        (Some(used), Some(limit)) if limit > 0 => format!(
                            "\ncommit {:.1} of {:.1} GB",
                            used as f64 / 1_073_741_824.0,
                            limit as f64 / 1_073_741_824.0
                        ),
                        _ => String::new(),
                    }
                ),
                warn: if hw.ram_single_channel_risk() {
                    Some("Single channel".into())
                } else {
                    None
                },
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::MONITOR,
                label: "DISPLAY",
                value: if hw.display_current_hz > 0 {
                    format!("{} Hz", hw.display_current_hz)
                } else {
                    "Unknown".into()
                },
                detail: {
                    let base = match (
                        choose_refresh(Mode::Maximum, &self.cfg, &rates),
                        choose_refresh(Mode::Efficient, &self.cfg, &rates),
                    ) {
                        (Some(a), Some(b)) => format!("Maximum {a} Hz · Efficient {b} Hz"),
                        _ => "Display rates not read".into(),
                    };
                    let res = if hw.display_width > 0 {
                        format!("{}×{} · ", hw.display_width, hw.display_height)
                    } else {
                        String::new()
                    };
                    let hdr = match hw.display_hdr {
                        Some(true) => " · HDR on",
                        Some(false) => " · HDR off",
                        None => "",
                    };
                    let modes = if hw.display_mode_count > 0 {
                        format!(" · {} modes", hw.display_mode_count)
                    } else {
                        String::new()
                    };
                    format!("{res}{base}{modes}{hdr}")
                },
                warn: None,
                chips: rates.iter().map(|r| format!("{r}")).collect(),
            },
            Tile {
                glyph: icons::HARD_DRIVE,
                label: "STORAGE",
                value: hw.storage.label().into(),
                detail: {
                    let mut parts: Vec<String> = Vec::new();
                    if !hw.storage_model.is_empty() {
                        parts.push(hw.storage_model.clone());
                    }
                    if !hw.storage_bus.is_empty() {
                        parts.push(hw.storage_bus.clone());
                    }
                    if let Some(gb) = hw.storage_capacity_gb {
                        parts.push(format!("{gb} GB system volume"));
                    }
                    if let Some(bytes) = hw.storage_free_bytes {
                        parts.push(format!("{} free", storage_free_label(bytes)));
                    }
                    if parts.is_empty() {
                        match hw.storage {
                            StorageKind::Unknown => "Bus not read, not guessed".into(),
                            StorageKind::Nvme => "Fast solid-state drive".into(),
                            StorageKind::Sata => "Solid-state drive".into(),
                            StorageKind::Hdd => "Spinning hard disk".into(),
                        }
                    } else {
                        parts.join(" · ")
                    }
                },
                warn: match hw.storage_free_bytes {
                    Some(b) if b < 6_000_000_000 => Some("Low free space".into()),
                    _ => None,
                },
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::APP_WINDOW,
                label: "OS",
                value: os_big,
                detail: match hw.uptime_seconds {
                    Some(s) => format!("{os_detail} · up {} (incl. sleep)", uptime_label(s)),
                    None => os_detail,
                },
                warn: None,
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::BATTERY_HIGH,
                label: "BATTERY",
                value: if hw.has_battery {
                    hw.battery_percent
                        .map(|b| format!("{b}%"))
                        .unwrap_or_else(|| "Present".into())
                } else {
                    "No battery".into()
                },
                detail: if hw.has_battery {
                    (match (hw.on_ac, hw.battery_health) {
                        (Some(true), Some(h)) => format!("Plugged in · health {h}%"),
                        (Some(true), None) => "Plugged in".into(),
                        (Some(false), Some(h)) => format!("On battery · health {h}%"),
                        (Some(false), None) => "On battery".into(),
                        (None, Some(h)) => format!("Power source unknown · health {h}%"),
                        _ => "Power source unknown".into(),
                    } + &battery_scan_estimate_suffix(
                        hw.on_ac,
                        hw.battery_percent,
                        hw.battery_full_mwh,
                        hw.discharge_watts,
                        hw.charge_watts,
                    ) + &match (
                        hw.battery_cycles,
                        hw.battery_design_mwh,
                        hw.battery_full_mwh,
                    ) {
                        (Some(c), _, _) => format!(" · {c} cycles"),
                        (None, Some(d), Some(f)) if d > 0 => {
                            format!(" · {:.1}/{:.1} Wh", f as f64 / 1000.0, d as f64 / 1000.0)
                        }
                        _ => String::new(),
                    })
                } else if kind == ChassisKind::Desktop {
                    "Desktop · lid settings skipped".into()
                } else {
                    "None detected".into()
                },
                warn: None,
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::WRENCH,
                label: "VENDOR SOFTWARE",
                value: hw
                    .vendor_software
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "None found".into()),
                detail: if hw.vendor_software.is_empty() {
                    "Windows layer is the control".into()
                } else if kind == ChassisKind::Desktop {
                    "Fan curve stays Auto".into()
                } else {
                    "Profile set by hand".into()
                },
                warn: None,
                chips: hw.vendor_software.iter().skip(1).cloned().collect(),
            },
            Tile {
                glyph: icons::INFO,
                label: "BIOS / PLANS",
                value: if hw.bios_version.is_empty() {
                    "Unknown".into()
                } else {
                    hw.bios_version.clone()
                },
                detail: format!(
                    "{}{} · active: {}",
                    if hw.bios_date.is_empty() {
                        "date unknown".into()
                    } else {
                        hw.bios_date.clone()
                    },
                    if hw.os_edition.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", hw.os_edition)
                    },
                    if hw.active_plan.is_empty() {
                        "unknown"
                    } else {
                        &hw.active_plan
                    }
                ),
                warn: None,
                chips: Vec::new(),
            },
        ];
        let cols = if width >= 1240.0 {
            4
        } else if width >= 860.0 {
            3
        } else {
            2
        };
        hardware_tiles(ui, &p, &tiles, cols);

        // ---- What AetherMode will do: two plain columns.
        ui.add_space(G5);
        section_head(
            ui,
            &p,
            "What AetherMode will do",
            "Every row is derived from this scan. Skipped rows say why.",
        );
        ui.add_space(G3);
        let max_rows = mode_plan(hw, &self.cfg, Mode::Maximum);
        let eff_rows = mode_plan(hw, &self.cfg, Mode::Efficient);
        let plan_h =
            PAD_CARD * 2.0 + 52.0 + G3 + max_rows.len().max(eff_rows.len()) as f32 * 36.0 + G2;
        if width >= 980.0 {
            two_card_row(
                ui,
                &p,
                plan_h,
                |ui| {
                    plan_column(
                        ui,
                        &p,
                        icons::LIGHTNING,
                        "Maximum",
                        "Full speed, plugged in",
                        &max_rows,
                    )
                },
                |ui| {
                    plan_column(
                        ui,
                        &p,
                        icons::LEAF,
                        "Efficient",
                        "Quiet, cool, saves battery",
                        &eff_rows,
                    )
                },
            );
        } else {
            for (glyph, title, sub, rows) in [
                (
                    icons::LIGHTNING,
                    "Maximum",
                    "Full speed, plugged in",
                    &max_rows,
                ),
                (
                    icons::LEAF,
                    "Efficient",
                    "Quiet, cool, saves battery",
                    &eff_rows,
                ),
            ] {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(width, plan_h), egui::Sense::hover());
                ui.painter().add(theme::card_shape(rect, &p));
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink(PAD_CARD))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_clip_rect(ui.clip_rect().intersect(rect.shrink(PAD_CARD)));
                plan_column(&mut child, &p, glyph, title, sub, rows);
                ui.add_space(G3);
            }
        }

        // ---- Power plans + apps found, as chips.
        ui.add_space(G5);
        let active_plan = match self.current {
            CurrentMode::Maximum => Some(Mode::Maximum.plan_name()),
            CurrentMode::Efficient => Some(Mode::Efficient.plan_name()),
            _ => None,
        };
        let chips = plan_chips(&hw.power_plans, active_plan.as_deref());
        let categories = app_category_counts(&hw.discovered_apps);
        // Name each app's GPU assignment under the running mode, so the
        // 42 W hunt can see whether Discord or a browser is pinned to
        // the discrete GPU. No mode running, nothing written, or the
        // user's own choice: the bare name, never a wrong assignment.
        let app_gpu_mode = match self.current {
            CurrentMode::Maximum => Some(Mode::Maximum),
            CurrentMode::Efficient => Some(Mode::Efficient),
            _ => None,
        };
        let app_gpu_chips: Vec<String> = hw
            .discovered_apps
            .iter()
            .map(|app| match app_gpu_mode {
                Some(mode) => match discovered_app_gpu_assignment(app, mode, &self.cfg, hw) {
                    Some(gpu) => format!("{} · {gpu}", app.name),
                    None => app.name.clone(),
                },
                None => app.name.clone(),
            })
            .collect();
        let bottom = |ui: &mut egui::Ui, left: bool, pad: f32| {
            if left {
                theme::card_title(
                    ui,
                    &p,
                    icons::LIST_BULLETS,
                    "Power plans",
                    "One Maximum, one Efficient. Duplicates are removed on apply.",
                );
                ui.add_space(G3);
                if chips.is_empty() {
                    ui.label(theme::rt(
                        "No existing plans were read.",
                        F::Reg,
                        13.5,
                        p.dim,
                    ));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                        theme::chip_tone(
                            ui,
                            &p,
                            None,
                            &format!("{} plans", hw.power_plans.len()),
                            p.accent_text,
                        );
                        for chip in &chips {
                            let label = if chip.count > 1 {
                                format!("{} ×{}", chip.name, chip.count)
                            } else {
                                chip.name.clone()
                            };
                            if chip.active {
                                theme::chip_tone(ui, &p, Some(icons::CHECK), &label, p.success);
                            } else {
                                theme::chip(ui, &p, None, &label);
                            }
                        }
                    });
                    let duplicate_mode_plans = chips.iter().any(|chip| {
                        chip.count > 1
                            && (chip.name == Mode::Maximum.plan_name()
                                || chip.name == Mode::Efficient.plan_name())
                    });
                    if duplicate_mode_plans {
                        ui.add_space(G2);
                        ui.label(theme::rt(
                            "Duplicate mode plans found. Applying a mode removes the extras and keeps one of each.",
                            F::Med,
                            12.5,
                            p.warning,
                        ));
                    }
                }
            } else {
                theme::card_title(
                    ui,
                    &p,
                    icons::SQUARES_FOUR,
                    "Apps found",
                    "GPU choice is set by category. Lists stay editable.",
                );
                ui.add_space(G3);
                if categories.is_empty() {
                    ui.label(theme::rt(
                        "No known browsers, chat apps or launchers found.",
                        F::Reg,
                        13.5,
                        p.dim,
                    ));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                        theme::chip_tone(
                            ui,
                            &p,
                            None,
                            &format!("{} apps", hw.discovered_apps.len()),
                            p.accent_text,
                        );
                        for (label, count, _) in &categories {
                            theme::chip_tone(ui, &p, None, &format!("{label} · {count}"), p.text);
                        }
                    });
                    ui.add_space(G2);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                        for label in &app_gpu_chips {
                            theme::chip(ui, &p, None, label);
                        }
                    });
                    ui.add_space(G3);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                        theme::chip_tone(
                            ui,
                            &p,
                            Some(icons::LEAF),
                            "Efficient: browsers power-saving",
                            p.text,
                        );
                        theme::chip_tone(
                            ui,
                            &p,
                            Some(icons::LIGHTNING),
                            "Games prefer discrete",
                            p.text,
                        );
                    });
                }
            }
            if pad > 0.0 {
                ui.add_space(pad);
            }
        };
        if width >= 980.0 {
            // Equal bottoms: pad the shorter card by last frame's
            // measured heights (content heights are stable per scan).
            let stored: [f32; 2] = ui.ctx().data_mut(|d| {
                d.get_temp(egui::Id::new("scan-bottom-h"))
                    .unwrap_or([0.0, 0.0])
            });
            let target = stored[0].max(stored[1]);
            let pads = [(target - stored[0]).max(0.0), (target - stored[1]).max(0.0)];
            let mut heights = [0.0f32; 2];
            ui.horizontal_top(|ui| {
                // Explicit G3 gap only: the default G2 item_spacing
                // also lands on both sides of add_space, which ran
                // this row 8 px past the right edge.
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                let col_w = theme::two_col_width(width);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    heights[0] =
                        theme::card_measured(ui, &p, |ui| bottom(ui, true, pads[0])).1 - pads[0];
                });
                ui.add_space(G3);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    heights[1] =
                        theme::card_measured(ui, &p, |ui| bottom(ui, false, pads[1])).1 - pads[1];
                });
            });
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("scan-bottom-h"), heights));
        } else {
            theme::card(ui, &p, |ui| bottom(ui, true, 0.0));
            ui.add_space(G3);
            theme::card(ui, &p, |ui| bottom(ui, false, 0.0));
        }

        ui.add_space(G5);
        self.scan_buttons(ui, true);
        ui.add_space(G4);
    }

    fn scan_buttons(&mut self, ui: &mut egui::Ui, has_hw: bool) {
        let p = self.pal;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Secondary,
                Some(icons::ARROW_CLOCKWISE),
                if self.detecting {
                    "Scanning..."
                } else {
                    "Re-scan (F5)"
                },
                0.0,
                H_CTRL + G1,
                !self.busy && !self.detecting,
            )
            .clicked()
            {
                self.rescan_async();
            }
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Primary,
                Some(icons::CHECK),
                "Continue to Dashboard",
                0.0,
                H_CTRL + G1,
                has_hw || !self.detecting,
            )
            .clicked()
            {
                self.go_to_tab(Tab::Dashboard);
                ui.ctx().request_repaint();
            }
            ui.label(theme::rt(
                "Nothing changes until you press Apply.",
                F::Reg,
                13.0,
                p.faint,
            ));
        });
    }

    /// Update banner on the Dashboard: the notification the old
    /// build never gave. One row, version both ways, Update now /
    /// What's new / Later. Later dismisses this version only; the
    /// About badge stays.
    fn update_banner(&mut self, ui: &mut egui::Ui) {
        if !self.update_banner_shows() {
            return;
        }
        let p = self.pal;
        let Some(release) = &self.update_release else {
            return;
        };
        let version = release.version.clone();
        let has_asset = release.asset.is_some();
        let busy = self.update_phase.busy();
        theme::card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G3, 0.0);
                ui.label(theme::icon_rt(icons::ARROW_CIRCLE_UP, false, 26.0, p.accent_text));
                ui.vertical(|ui| {
                    ui.label(theme::rt(
                        format!("Update {} available", version),
                        F::Sb,
                        16.0,
                        p.text,
                    ));
                    ui.label(theme::rt(
                        if has_asset {
                            format!(
                                "You have {APP_VERSION}. Downloads, verifies, installs and reopens by itself."
                            )
                        } else {
                            format!(
                                "You have {APP_VERSION}. This release has no AetherMode.exe to install; download it from the release page."
                            )
                        },
                        F::Reg,
                        12.5,
                        p.dim,
                    ));
                });
            });
            if busy {
                ui.add_space(G3);
                let frac = match self.update_phase {
                    UpdatePhase::Downloading { done, total } if total > 0 => {
                        done as f32 / total as f32
                    }
                    _ => 1.0,
                };
                theme::progress_bar(ui, &p, frac, p.accent);
                ui.add_space(G2);
                ui.label(theme::rt(
                    self.update_phase.label(Some(&version)),
                    F::Reg,
                    12.5,
                    p.dim,
                ));
            } else {
                ui.add_space(G3);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Primary,
                        Some(icons::DOWNLOAD_SIMPLE),
                        "Update now",
                        0.0,
                        H_CTRL,
                        !self.busy && has_asset,
                    )
                    .clicked()
                    {
                        self.install_update();
                    }
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::INFO),
                        "What's new",
                        0.0,
                        H_CTRL,
                        true,
                    )
                    .clicked()
                    {
                        self.go_to_tab(Tab::About);
                    }
                    if theme::button(ui, &p, BtnKind::Ghost, "Later", 0.0, H_CTRL, true).clicked() {
                        self.dismiss_update();
                    }
                });
            }
        });
        ui.add_space(G4);
    }

    /// Release notes rendered as styled text: headings, section
    /// labels, bullets with bold leads. Raw markdown never reaches
    /// the screen.
    ///
    /// Exact geometry, measured with the real fonts: the caller
    /// passes the notes content width (card inner minus box padding
    /// and the scrollbar gutter, see theme::notes_content_width),
    /// bullet text wraps at that width minus the measured bullet
    /// glyph and one gap, and every block is allocated its measured
    /// galley height and painted clipped to its own rect. The old
    /// code put bullets in a horizontal layout, where egui labels
    /// default to Extend and overwrite the job wrap width with
    /// infinity: bullets ran in one line past the box, the card and
    /// the window edge, clipped mid-word.
    fn note_span_job(
        spans: &[update::NoteSpan],
        size: f32,
        wrap_w: f32,
        p: &Palette,
    ) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = wrap_w.max(0.0);
        // Word wrap, never break-anywhere: break_anywhere filled
        // each line by splitting ordinary words mid-word at the
        // edge. A single token longer than the line still breaks
        // inside the box (covered by the bullet wrap test).
        for span in spans {
            let (kind, color) = if span.bold {
                (F::Sb, p.text)
            } else if span.code {
                (F::Mono, p.accent_text)
            } else {
                (F::Reg, p.dim)
            };
            job.append(
                &span.text,
                0.0,
                egui::TextFormat {
                    font_id: theme::font_id(kind, size),
                    color,
                    ..Default::default()
                },
            );
        }
        job
    }

    /// Measured height of one notes block at the content width,
    /// plus the exact gaps before and after it. Height and render
    /// share this, so the box height can never drift from the
    /// painted rows.
    fn note_block_metrics(
        &self,
        ui: &egui::Ui,
        block: &update::NoteBlock,
        content_w: f32,
        p: &Palette,
    ) -> (f32, f32, f32) {
        match block {
            update::NoteBlock::Heading(text) => {
                let h = theme::wrapped_height(ui, text, theme::font_id(F::Sb, 15.0), content_w);
                (h.max(20.0), 0.0, G2)
            }
            update::NoteBlock::Section(text) => {
                let h = theme::wrapped_height(
                    ui,
                    &text.to_uppercase(),
                    theme::font_id(F::Sb, 11.5),
                    content_w,
                );
                (h.max(16.0), G2, G1)
            }
            update::NoteBlock::Bullet(spans) => {
                let bullet_w = theme::text_width(ui, "\u{2022}", theme::font_id(F::Reg, 13.0));
                let text_w = theme::notes_bullet_text_width(content_w, bullet_w);
                let h = ui
                    .painter()
                    .layout_job(Self::note_span_job(spans, 13.0, text_w, p))
                    .size()
                    .y;
                (h.max(17.0), 0.0, G1)
            }
            update::NoteBlock::Para(spans) => {
                let h = ui
                    .painter()
                    .layout_job(Self::note_span_job(spans, 13.0, content_w, p))
                    .size()
                    .y;
                (h.max(17.0), 0.0, G2)
            }
        }
    }

    /// Notes box inner height from measured content, capped at
    /// 300 px: short notes get no dead space, long notes scroll
    /// inside the cap. The first block carries no gap before it,
    /// so the top line is never half-cut at rest.
    fn update_notes_height(&self, ui: &egui::Ui, content_w: f32, p: &Palette) -> f32 {
        let mut h = 0.0f32;
        for (i, block) in self.update_notes.iter().enumerate() {
            let (block_h, gap_before, gap_after) = self.note_block_metrics(ui, block, content_w, p);
            if i > 0 {
                h += gap_before;
            }
            h += block_h;
            if i + 1 < self.update_notes.len() {
                h += gap_after;
            }
        }
        h.min(300.0)
    }

    fn release_notes_ui(&self, ui: &mut egui::Ui, p: &Palette, content_w: f32) {
        let saved_spacing = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        for (i, block) in self.update_notes.iter().enumerate() {
            let (block_h, gap_before, gap_after) = self.note_block_metrics(ui, block, content_w, p);
            if i > 0 && gap_before > 0.0 {
                ui.add_space(gap_before);
            }
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(content_w, block_h), egui::Sense::hover());
            let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
            match block {
                update::NoteBlock::Heading(text) => {
                    theme::paint_wrapped(&painter, rect, text, theme::font_id(F::Sb, 15.0), p.text);
                }
                update::NoteBlock::Section(text) => {
                    theme::paint_wrapped(
                        &painter,
                        rect,
                        &text.to_uppercase(),
                        theme::font_id(F::Sb, 11.5),
                        p.accent_text,
                    );
                }
                update::NoteBlock::Bullet(spans) => {
                    let bullet_w = theme::text_width(ui, "\u{2022}", theme::font_id(F::Reg, 13.0));
                    let text_w = theme::notes_bullet_text_width(content_w, bullet_w);
                    let galley = ui
                        .painter()
                        .layout_job(Self::note_span_job(spans, 13.0, text_w, p));
                    let first_line_h = galley
                        .rows
                        .first()
                        .map(|row| row.rect.height())
                        .unwrap_or(17.0);
                    theme::paint_centered(
                        &painter,
                        egui::pos2(
                            rect.left() + bullet_w * 0.5,
                            rect.top() + first_line_h * 0.5,
                        ),
                        "\u{2022}",
                        theme::font_id(F::Reg, 13.0),
                        p.accent_text,
                    );
                    let text_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.left() + bullet_w + G2, rect.top()),
                        egui::vec2(text_w, block_h),
                    );
                    painter
                        .with_clip_rect(ui.clip_rect().intersect(text_rect))
                        .galley(text_rect.min, galley, p.dim);
                }
                update::NoteBlock::Para(spans) => {
                    let galley = ui
                        .painter()
                        .layout_job(Self::note_span_job(spans, 13.0, content_w, p));
                    painter.galley(rect.min, galley, p.dim);
                }
            }
            if i + 1 < self.update_notes.len() && gap_after > 0.0 {
                ui.add_space(gap_after);
            }
        }
        ui.spacing_mut().item_spacing = saved_spacing;
    }

    fn dashboard(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let has_hw = self.hw.is_some();
        let elevated = self.hw.as_ref().map(|h| h.elevated).unwrap_or(false);
        let portable = self
            .hw
            .as_ref()
            .map(|h| h.machine_kind().is_portable())
            .unwrap_or(true);
        let desktop = self
            .hw
            .as_ref()
            .map(|h| h.machine_kind() == ChassisKind::Desktop)
            .unwrap_or(false);
        let hybrid = self
            .hw
            .as_ref()
            .map(|h| h.cpu_perf_cores.is_some() && h.cpu_eff_cores.is_some())
            .unwrap_or(false);
        let width = ui.available_width();
        let side_by_side = width >= 760.0;

        // Why-lines, derived from the real SmartSafe table (power_settings)
        // and this panel: boost/EPP AC-DC, parking, refresh, Energy Saver,
        // fans. Nothing here claims a value the apply does not write.
        let max_hz = self
            .hw
            .as_ref()
            .and_then(|h| choose_refresh(Mode::Maximum, &self.cfg, &h.display_rates_hz));
        let eff_hz = self
            .hw
            .as_ref()
            .and_then(|h| choose_refresh(Mode::Efficient, &self.cfg, &h.display_rates_hz));
        let max_lines = mode_card_lines(Mode::Maximum, desktop, hybrid, max_hz, &self.cfg);
        let eff_lines = mode_card_lines(Mode::Efficient, desktop, hybrid, eff_hz, &self.cfg);
        let _ = portable;

        self.update_banner(ui);
        self.first_apply_guide(ui);

        // ---- Two Mode Cards, side by side or stacked when narrow.
        // Equal width, equal height, same inner grid in both cards:
        // radio at +20, title and why-lines at +52, lines every 24 px.
        let gap = G4;
        let card_w = if side_by_side {
            (width - gap) / 2.0
        } else {
            width
        };
        let cards_h = if side_by_side {
            H_MODE_CARD
        } else {
            H_MODE_CARD * 2.0 + gap
        };
        let (cards_rect, _) =
            ui.allocate_exact_size(egui::vec2(width, cards_h), egui::Sense::hover());
        for (i, (mode, title, lines)) in [
            (Mode::Maximum, "Maximum", &max_lines),
            (Mode::Efficient, "Efficient", &eff_lines),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = if side_by_side {
                egui::Rect::from_min_size(
                    egui::Pos2::new(
                        cards_rect.left() + i as f32 * (card_w + gap),
                        cards_rect.top(),
                    ),
                    egui::vec2(card_w, H_MODE_CARD),
                )
            } else {
                egui::Rect::from_min_size(
                    egui::Pos2::new(
                        cards_rect.left(),
                        cards_rect.top() + i as f32 * (H_MODE_CARD + gap),
                    ),
                    egui::vec2(card_w, H_MODE_CARD),
                )
            };
            let selected = self.target == mode;
            let active = matches!(
                (mode, self.current),
                (Mode::Maximum, CurrentMode::Maximum) | (Mode::Efficient, CurrentMode::Efficient)
            );
            let resp = ui.interact(
                rect,
                ui.id().with(("mode-card", i)),
                if self.busy {
                    egui::Sense::hover()
                } else {
                    egui::Sense::click()
                },
            );
            theme::scroll_focus_into_view(&resp);
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    !self.busy,
                    selected,
                    format!("{}{}", mode.label(), if active { ", active" } else { "" }),
                )
            });
            if !self.busy
                && (resp.clicked()
                    || (resp.has_focus()
                        && ui.input(|inp| {
                            inp.key_pressed(egui::Key::Enter) || inp.key_pressed(egui::Key::Space)
                        })))
            {
                self.target = mode;
                self.target_picked = true;
            }
            let painter = ui.painter();
            painter.rect_filled(
                rect,
                R_CARD,
                if !selected && resp.hovered() && !self.busy {
                    p.hover
                } else {
                    p.card
                },
            );
            painter.rect_stroke(
                rect,
                R_CARD,
                Stroke::new(
                    if selected { 1.5_f32 } else { 1.0_f32 },
                    if selected { p.accent } else { p.border },
                ),
            );
            theme::focus_ring(painter, rect, R_CARD, resp.has_focus(), &p);
            // Radio circle, dead-centred on the title line.
            let title_cy = rect.top() + PAD_CARD + 16.0;
            let radio_c = egui::Pos2::new(rect.left() + PAD_CARD + 10.0, title_cy);
            painter.circle_stroke(
                radio_c,
                10.0,
                Stroke::new(2.0_f32, if selected { p.accent } else { p.faint }),
            );
            if selected {
                painter.circle_filled(radio_c, 5.0, p.accent);
            }
            let text_x = rect.left() + PAD_CARD + 32.0;
            theme::paint_left_centered(
                painter,
                text_x,
                title_cy,
                title,
                theme::font_id(F::Sb, 24.0),
                if selected { p.text } else { p.dim },
            );
            if active {
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_max(
                        egui::Pos2::new(rect.center().x, rect.top() + PAD_CARD),
                        egui::Pos2::new(rect.right() - PAD_CARD, rect.top() + PAD_CARD + 32.0),
                    ),
                    "Active",
                    theme::font_id(F::Med, 12.5),
                    p.success,
                    true,
                );
            }
            // Why-lines: dash and text share one x in both cards, rows on
            // a fixed 24 px pitch, elided inside the card, never over it.
            for (row, line) in lines.iter().enumerate() {
                let cy = rect.top() + PAD_CARD + 32.0 + G3 + 12.0 + row as f32 * 24.0;
                theme::paint_left_centered(
                    painter,
                    text_x,
                    cy,
                    "\u{2014}",
                    theme::font_id(F::Reg, 13.0),
                    p.faint,
                );
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_max(
                        egui::Pos2::new(text_x + G5, cy - 12.0),
                        egui::Pos2::new(rect.right() - PAD_CARD, cy + 12.0),
                    ),
                    line,
                    theme::font_id(F::Reg, 13.0),
                    p.dim,
                    false,
                );
            }
            if !self.busy && resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        ui.add_space(G4);

        // ---- Full-width Apply, progress in place while busy.
        let apply_enabled =
            !self.busy && !self.detecting && !self.update_phase.busy() && has_hw && elevated;
        let label = match self.target {
            Mode::Maximum => "Apply Maximum",
            Mode::Efficient => "Apply Efficient",
        };
        let resp = theme::apply_button(
            ui,
            &p,
            label,
            apply_enabled,
            if self.busy { Some(self.progress) } else { None },
            &self.progress_label,
        );
        let resp = if has_hw && !elevated {
            resp.on_hover_text("Relaunch as administrator first")
        } else {
            resp
        };
        if resp.clicked() {
            let source = self.hw.as_ref().map(|h| h.on_ac).unwrap_or(None);
            if self.target == Mode::Maximum && maximum_on_battery_confirm_needed(source, portable) {
                self.modal = Modal::MaxOnBattery;
            } else {
                let mode = self.target;
                self.apply(mode);
            }
        }
        ui.add_space(G2);
        // Caption centred under the button, or the admin relaunch row.
        if has_hw && !elevated {
            let warn = "Not administrator. Applying is blocked.";
            let font = theme::font_id(F::Med, 12.5);
            let warn_w = theme::text_width(ui, warn, font.clone());
            let btn_label = "Relaunch as administrator";
            let btn_w = theme::text_width(ui, btn_label, theme::font_id(F::Med, 13.0))
                + 16.0
                + G2
                + G3 * 2.0;
            let group_w = warn_w + G3 + btn_w;
            // Narrow: warning and button stack, both centred. One
            // centred group wider than the page painted past both
            // edges and cut the button off.
            let stacked = group_w > width;
            let row_h = if stacked {
                20.0 + G2 + H_CTRL_SM
            } else {
                H_CTRL_SM
            };
            let (row, _) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
            let btn_rect = if stacked {
                theme::paint_centered_wrapped(
                    ui.painter(),
                    egui::Rect::from_min_size(row.min, egui::vec2(width, 20.0)),
                    warn,
                    font,
                    p.warning,
                    1,
                );
                egui::Rect::from_min_size(
                    egui::Pos2::new(row.center().x - btn_w * 0.5, row.top() + 20.0 + G2),
                    egui::vec2(btn_w, H_CTRL_SM),
                )
            } else {
                let gx = row.center().x - group_w * 0.5;
                theme::paint_left_centered(ui.painter(), gx, row.center().y, warn, font, p.warning);
                egui::Rect::from_min_size(
                    egui::Pos2::new(gx + warn_w + G3, row.top()),
                    egui::vec2(btn_w, H_CTRL_SM),
                )
            };
            let mut btn_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(btn_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            if theme::button_icon(
                &mut btn_ui,
                &p,
                BtnKind::Secondary,
                Some(icons::ARROW_CLOCKWISE),
                btn_label,
                btn_w,
                H_CTRL_SM,
                !self.busy && !self.update_phase.busy(),
            )
            .clicked()
            {
                // Relaunching closes this window: save first.
                if !self.save_before_exit() {
                    return;
                }
                match platform::relaunch_elevated() {
                    Ok(()) => {
                        self.push_log(
                            "Elevated copy launched; closing this window.".into(),
                            LogLevel::Ok,
                        );
                        self.close_confirmed = true;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => self.toast(format!("Elevation failed: {e}"), false),
                }
            }
        } else {
            let (caption, tone) = match apply_button_caption_low_battery(
                self.hw.as_ref().map(|h| h.on_ac).unwrap_or(None),
                portable,
                self.target == Mode::Maximum,
                self.hw.as_ref().and_then(|h| h.battery_percent),
                self.cfg.low_battery_warning_percent,
            ) {
                Some(text) => (text, ApplyCaptionTone::Warning),
                None => {
                    let (text, tone) = apply_button_caption(
                        self.hw.as_ref().map(|h| h.on_ac).unwrap_or(None),
                        portable,
                        self.target == Mode::Maximum,
                        self.settings_dirty(),
                    );
                    (text.to_string(), tone)
                }
            };
            let color = match tone {
                ApplyCaptionTone::Warning => p.warning,
                ApplyCaptionTone::Success => p.success,
                ApplyCaptionTone::Neutral => p.faint,
            };
            let cap_font = theme::font_id(F::Reg, 12.5);
            let cap_h = theme::wrapped_height(ui, &caption, cap_font.clone(), width).max(20.0);
            let (cr, _) = ui.allocate_exact_size(egui::vec2(width, cap_h), egui::Sense::hover());
            theme::paint_centered_wrapped(ui.painter(), cr, &caption, cap_font, color, 4);
        }
        ui.add_space(G4);

        // ---- Four flat stat cards, real data only.
        Self::gauge_strip(p, self.sensors, ui, &self.hw, width);
        ui.add_space(G4);

        // ---- Live graph + verified values.
        self.graph_and_table(ui, width, side_by_side);
        ui.add_space(G4);

        // ---- Detected machine + last apply: full-width skim cards.
        // No label/value walls, no values stranded at the far right.
        let tile_cols = if width >= 1240.0 {
            4
        } else if width >= 860.0 {
            3
        } else {
            2
        };
        theme::card(ui, &p, |ui| {
            Self::detected_card(
                ui,
                &p,
                &self.hw,
                tile_cols,
                self.reduced_motion,
                self.detecting,
            )
        });
        ui.add_space(G4);
        theme::card(ui, &p, |ui| {
            Self::last_apply_card(
                ui,
                &p,
                &self.last_report,
                &self.state.last_mode,
                &self.state.last_apply_time,
            )
        });
        ui.add_space(G4);

        // ---- Actions row.
        ui.horizontal_wrapped(|ui| {
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Secondary,
                Some(icons::MAGNIFYING_GLASS),
                &format!("Check drift ({})", self.target.label()),
                0.0,
                H_CTRL,
                !self.busy && !self.detecting && !self.update_phase.busy(),
            )
            .clicked()
            {
                self.drift_async();
            }
            ui.add_space(G2);
            let has_backup = self.has_backup();
            let resp = theme::button_icon(
                ui,
                &p,
                BtnKind::Danger,
                Some(icons::ARROW_COUNTER_CLOCKWISE),
                "Roll back",
                0.0,
                H_CTRL,
                !self.busy && !self.detecting && !self.update_phase.busy() && has_backup,
            );
            let resp = if !has_backup {
                resp.on_hover_text(
                    "No backup yet. Apply a mode first; rollback restores the snapshot taken before it.",
                )
            } else {
                resp
            };
            if resp.clicked() {
                self.modal = Modal::Rollback;
            }
            ui.add_space(G2);
            let label = if self.detecting {
                "Scanning..."
            } else {
                "Re-scan (F5)"
            };
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Secondary,
                Some(icons::ARROW_CLOCKWISE),
                label,
                0.0,
                H_CTRL,
                !self.busy && !self.detecting,
            )
            .clicked()
            {
                self.go_to_tab(Tab::Scan);
                self.rescan_async();
            }
        });

        if self.busy {
            ui.add_space(G4);
            theme::card(ui, &p, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                    theme::spinner(ui, &p, 18.0, self.reduced_motion);
                    // Exact label column between spinner and the
                    // elapsed time, so a long step name wraps in
                    // its column instead of running under the time.
                    let elapsed = self.busy_since.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                    let elapsed_text = format!("{elapsed} s");
                    let elapsed_w =
                        theme::text_width(ui, &elapsed_text, theme::font_id(F::Reg, 12.5));
                    let label_w = (ui.available_width() - elapsed_w - G2).max(0.0);
                    ui.vertical(|ui| {
                        ui.set_width(label_w);
                        ui.label(theme::rt(&self.progress_label, F::Med, 13.5, p.text));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::rt(elapsed_text, F::Reg, 12.5, p.faint));
                    });
                });
                ui.add_space(G3);
                theme::progress_bar(ui, &p, self.progress, p.accent);
                ui.add_space(G3);
                for line in self
                    .log
                    .iter()
                    .rev()
                    .take(5)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                {
                    ui.label(theme::rt(
                        truncate(&line.text, 120),
                        F::Mono,
                        11.5,
                        level_color(&p, line.level),
                    ));
                }
            });
        }

        if let Some(report) = &self.last_report {
            // Dashboard stays clean: only real manual actions here.
            // The ~152 per-setting Why lines are detail on demand,
            // collapsed in the Live log behind its section header.
            let (actions, why_count) = split_manual(&report.manual);
            if !actions.is_empty() || why_count > 0 {
                ui.add_space(G4);
                let mut show_why = false;
                theme::card(ui, &p, |ui| {
                    theme::card_title(
                        ui,
                        &p,
                        icons::LIST_BULLETS,
                        "Manual checks",
                        "Only what the app cannot safely set itself.",
                    );
                    ui.add_space(G3);
                    let mut shown: Vec<&str> = actions.clone();
                    if let Some(hw) = &self.hw {
                        let brand = hw.brand();
                        let vendor_manual = report.steps.iter().any(|s| {
                            s.name == "Vendor profile" || s.name == "Vendor profile (manual)"
                        });
                        if vendor_manual {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                                ui.label(theme::icon_rt(icons::INFO, false, 14.0, p.warning));
                                ui.add(
                                    egui::Label::new(theme::rt(
                                        brand.manual_notice(),
                                        F::Med,
                                        12.5,
                                        p.warning,
                                    ))
                                    .wrap_mode(egui::TextWrapMode::Wrap),
                                );
                            });
                            ui.add_space(G2);
                            // The banner already says it; do not
                            // repeat the same line in the list.
                            shown.retain(|line| !line.contains("was not changed by this app"));
                        }
                    }
                    if !shown.is_empty() {
                        check_list(ui, &p, &shown, 13.5);
                    }
                    if why_count > 0 {
                        ui.add_space(G3);
                        if theme::button_icon(
                            ui,
                            &p,
                            BtnKind::Secondary,
                            Some(icons::SCROLL),
                            &format!("Show why each setting ({why_count})"),
                            0.0,
                            H_CTRL,
                            true,
                        )
                        .on_hover_text("Opens the collapsed Why section in the Live log")
                        .clicked()
                        {
                            show_why = true;
                        }
                    }
                });
                if show_why {
                    // Open the Why section in the Live log, searchable
                    // there, instead of dumping it on the Dashboard.
                    for section in log_sections(&self.log) {
                        if section.group == LogGroup::Why {
                            self.log_toggled.insert(self.log[section.start].seq);
                        }
                    }
                    self.log_filter.clear();
                    self.log_level_filter = None;
                    self.log_follow = false;
                    self.go_to_tab(Tab::Log);
                }
            }
        }
    }

    fn detected_card(
        ui: &mut egui::Ui,
        p: &Palette,
        hw: &Option<Hardware>,
        cols: usize,
        reduced_motion: bool,
        detecting: bool,
    ) {
        theme::card_title(
            ui,
            p,
            icons::DESKTOP_TOWER,
            "Detected machine",
            "The short version. Full detail is on the Scan page.",
        );
        ui.add_space(G3);
        match hw {
            Some(h) => {
                let kind = h.machine_kind();
                let featured = featured_gpu_with_display(&h.gpus, &h.display_gpus);
                let (os_big, os_detail) = split_os_build(&h.os_build);
                let tiles = vec![
                    Tile {
                        glyph: match kind {
                            ChassisKind::Desktop => icons::DESKTOP_TOWER,
                            ChassisKind::Handheld => icons::GAME_CONTROLLER,
                            _ => icons::LAPTOP,
                        },
                        label: "MACHINE",
                        value: short_machine_name(&h.manufacturer, &h.model),
                        detail: format!("{} · {}", kind.label(), h.brand().label()),
                        warn: None,
                        chips: Vec::new(),
                    },
                    Tile {
                        glyph: icons::CPU,
                        label: "CPU",
                        value: short_cpu_name(&h.cpu),
                        detail: format!("{} logical processors", h.logical_processors),
                        warn: None,
                        chips: Vec::new(),
                    },
                    Tile {
                        glyph: icons::GRAPHICS_CARD,
                        label: "GPU",
                        value: featured
                            .as_deref()
                            .map(short_gpu_name)
                            .unwrap_or_else(|| "Unknown".into()),
                        detail: {
                            let real = real_gpus(&h.gpus);
                            if real.len() > 1 {
                                format!("{} adapters", real.len())
                            } else if featured
                                .as_deref()
                                .is_some_and(|f| gpu_drives_display(f, &h.display_gpus))
                            {
                                "Driving display".into()
                            } else {
                                "Not driving a display".into()
                            }
                        },
                        warn: None,
                        chips: Vec::new(),
                    },
                    Tile {
                        glyph: icons::MEMORY,
                        label: "RAM",
                        value: if h.ram_total_gb > 0 {
                            format!("{} GB", h.ram_total_gb)
                        } else {
                            "Unknown".into()
                        },
                        detail: format!(
                            "{} sticks{}",
                            h.ram_sticks,
                            if h.ram_speed_mhz > 0 {
                                format!(" · {} MHz", h.ram_speed_mhz)
                            } else {
                                String::new()
                            }
                        ),
                        warn: if h.ram_single_channel_risk() {
                            Some("Single channel".into())
                        } else {
                            None
                        },
                        chips: Vec::new(),
                    },
                    Tile {
                        glyph: icons::MONITOR,
                        label: "DISPLAY",
                        value: if h.display_current_hz > 0 {
                            format!("{} Hz", h.display_current_hz)
                        } else {
                            "Unknown".into()
                        },
                        detail: if h.display_rates_hz.is_empty() {
                            "Rates not read".into()
                        } else {
                            format!(
                                "Panel {} Hz",
                                h.display_rates_hz
                                    .iter()
                                    .map(|r| r.to_string())
                                    .collect::<Vec<_>>()
                                    .join("/")
                            )
                        },
                        warn: None,
                        chips: Vec::new(),
                    },
                    Tile {
                        glyph: icons::BATTERY_HIGH,
                        label: "BATTERY",
                        value: if h.has_battery {
                            h.battery_percent
                                .map(|b| format!("{b}%"))
                                .unwrap_or_else(|| "Present".into())
                        } else {
                            "No battery".into()
                        },
                        detail: if h.has_battery {
                            detected_battery_tile_detail(h)
                        } else if h.machine_kind() == ChassisKind::Desktop {
                            "Desktop".into()
                        } else {
                            "No battery detected".into()
                        },
                        warn: None,
                        chips: Vec::new(),
                    },
                    Tile {
                        glyph: icons::APP_WINDOW,
                        label: "OS",
                        value: os_big,
                        detail: os_detail,
                        warn: None,
                        chips: Vec::new(),
                    },
                    Tile {
                        glyph: icons::HARD_DRIVE,
                        label: "STORAGE",
                        value: h.storage.label().into(),
                        detail: if h.storage == StorageKind::Unknown {
                            "Not read, not guessed".into()
                        } else {
                            "Detected".into()
                        },
                        warn: None,
                        chips: Vec::new(),
                    },
                ];
                mini_tiles(ui, p, &tiles, cols);
                ui.add_space(G3);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                    theme::chip_tone(
                        ui,
                        p,
                        Some(icons::SHIELD_CHECK),
                        if h.elevated {
                            "Administrator: Yes"
                        } else {
                            "Administrator: No"
                        },
                        if h.elevated { p.success } else { p.warning },
                    );
                    theme::chip_tone(
                        ui,
                        p,
                        Some(icons::WRENCH),
                        &if h.vendor_software.is_empty() {
                            "Vendor software: none".to_string()
                        } else {
                            h.vendor_software.join(", ")
                        },
                        p.text,
                    );
                    theme::chip_tone(ui, p, Some(icons::FAN), &fan_boost_label(), p.success);
                });
            }
            None if detecting => {
                ui.horizontal(|ui| {
                    theme::spinner(ui, p, 16.0, reduced_motion);
                    ui.add_space(G2);
                    ui.label(theme::rt("Scanning this machine...", F::Med, 14.0, p.dim));
                });
            }
            None => {
                // Failed first scan: static text, no spinner. A
                // spinner here repainted at vsync rate forever
                // while claiming to scan.
                ui.label(theme::rt(
                    "Scan did not finish. Press F5 to scan again.",
                    F::Med,
                    14.0,
                    p.dim,
                ));
            }
        }
    }

    fn last_apply_card(
        ui: &mut egui::Ui,
        p: &Palette,
        report: &Option<Report>,
        state_last: &Option<String>,
        state_time: &str,
    ) {
        theme::card_title(
            ui,
            p,
            icons::SHIELD_CHECK,
            "Last apply",
            "What happened, and what was checked after.",
        );
        ui.add_space(G3);
        match report {
            Some(r) => {
                let color = if r.rollback_error.is_some() || r.rolled_back {
                    p.danger
                } else if r.failures() > 0 {
                    p.warning
                } else {
                    p.success
                };
                ui.label(theme::rt(r.headline(), F::Sb, 19.0, color));
                ui.add_space(G3);
                let ok_count = r.steps.iter().filter(|s| s.ok).count();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                    if !r.finished_at.is_empty() {
                        theme::chip_tone(
                            ui,
                            p,
                            Some(icons::CLOCK),
                            &format!("Finished {}", r.finished_at),
                            p.text,
                        );
                    }
                    theme::chip_tone(
                        ui,
                        p,
                        Some(icons::CHECK_CIRCLE),
                        &format!("Steps: {ok_count} ok · {} failed", r.failures()),
                        if r.failures() == 0 {
                            p.success
                        } else {
                            p.warning
                        },
                    );
                    if r.verify_checked > 0 {
                        theme::chip_tone(
                            ui,
                            p,
                            Some(icons::SHIELD_CHECK),
                            &format!("Verified {}/{} values", r.verify_ok, r.verify_checked),
                            if r.verify_ok == r.verify_checked {
                                p.success
                            } else {
                                p.warning
                            },
                        );
                    }
                    theme::chip_tone(
                        ui,
                        p,
                        Some(icons::LIST_BULLETS),
                        &format!("Manual checks: {}", split_manual(&r.manual).0.len()),
                        p.text,
                    );
                    theme::chip_tone(
                        ui,
                        p,
                        Some(icons::ARROW_COUNTER_CLOCKWISE),
                        if r.backup_path.is_some() {
                            "Backup saved"
                        } else {
                            "No backup"
                        },
                        if r.backup_path.is_some() {
                            p.success
                        } else {
                            p.warning
                        },
                    );
                    if r.rolled_back {
                        theme::chip_tone(
                            ui,
                            p,
                            Some(icons::WARNING_CIRCLE),
                            "Rolled back",
                            p.danger,
                        );
                    }
                });
                if r.verify_checked > 0 {
                    ui.add_space(G3);
                    let width = ui.available_width();
                    let (strip, _) =
                        ui.allocate_exact_size(egui::vec2(width, 56.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(strip, R_CTRL, theme::tint(p, color));
                    ui.painter()
                        .rect_stroke(strip, R_CTRL, Stroke::new(1.0_f32, p.border));
                    theme::paint_centered(
                        ui.painter(),
                        egui::Pos2::new(strip.left() + 28.0, strip.center().y),
                        icons::SHIELD_CHECK,
                        theme::icon_font(22.0),
                        color,
                    );
                    theme::paint_left_centered(
                        ui.painter(),
                        strip.left() + 48.0,
                        strip.center().y - 10.0,
                        &format!("{}/{} values verified", r.verify_ok, r.verify_checked),
                        theme::font_id(F::Sb, 14.5),
                        p.text,
                    );
                    theme::paint_elided(
                        ui.painter(),
                        egui::Rect::from_min_max(
                            egui::Pos2::new(strip.left() + 48.0, strip.center().y),
                            egui::Pos2::new(strip.right() - G3, strip.bottom()),
                        ),
                        "Read back exact after apply. Drift check re-verifies any time.",
                        theme::font_id(F::Reg, 12.5),
                        p.dim,
                        false,
                    );
                }
            }
            None => {
                ui.label(theme::rt(
                    "No mode applied yet this session.",
                    F::Sb,
                    17.0,
                    p.text,
                ));
                ui.add_space(G1);
                ui.label(theme::rt(
                    "Pick a mode above and press Apply. Backup first, verify after.",
                    F::Reg,
                    13.5,
                    p.dim,
                ));
                if let Some(last) = state_last {
                    ui.add_space(G3);
                    theme::chip_tone(
                        ui,
                        p,
                        Some(icons::CLOCK),
                        &format!(
                            "Last applied: {last}{}",
                            if state_time.is_empty() {
                                String::new()
                            } else {
                                format!(" · {state_time}")
                            }
                        ),
                        p.text,
                    );
                }
            }
        }
    }

    /// Four arc gauges. Slot selection is the tested gauge_plan: a real
    /// reading always wins over a placeholder, so a desktop shows CPU
    /// load, GPU state/load, display and RAM instead of dead gauges, and
    /// a hybrid laptop shows temperatures and fan where the vendor
    /// source answers. GPU Asleep appears only on positive evidence
    /// (gpu_state); a display-driving GPU reads Active.
    fn gauge_strip(p: Palette, s: Sensors, ui: &mut egui::Ui, hw: &Option<Hardware>, width: f32) {
        struct Gauge {
            label: String,
            value: String,
            sub: String,
            fraction: Option<f32>,
            color: egui::Color32,
        }
        let kind = hw
            .as_ref()
            .map(|h| h.machine_kind())
            .unwrap_or(ChassisKind::Unknown);
        let has_battery = hw.as_ref().map(|h| h.has_battery).unwrap_or(false);
        let plan = gauge_plan(kind, has_battery, &s);
        let cpu_name = hw
            .as_ref()
            .map(|h| short_cpu_name(&h.cpu))
            .unwrap_or_else(|| "detecting".into());
        let make = |slot: GaugeKind| -> Gauge {
            match slot {
                GaugeKind::CpuLoad => match s.cpu_load_percent {
                    Some(l) => Gauge {
                        label: "CPU LOAD".into(),
                        value: format!("{l:.0}%"),
                        sub: cpu_name.clone(),
                        fraction: Some(gauge_fraction(l, 0.0, 100.0)),
                        color: if l >= 90.0 {
                            p.danger
                        } else if l >= 75.0 {
                            p.warning
                        } else {
                            p.accent
                        },
                    },
                    None => Gauge {
                        label: "CPU LOAD".into(),
                        value: "Measuring".into(),
                        sub: cpu_name.clone(),
                        fraction: None,
                        color: p.faint,
                    },
                },
                GaugeKind::Gpu => {
                    let real = hw.as_ref().map(|h| real_gpus(&h.gpus)).unwrap_or_default();
                    let discrete_name = real
                        .iter()
                        .find(|g| is_discrete_gpu(g))
                        .map(|g| short_gpu_name(g));
                    let integrated_name = real
                        .iter()
                        .find(|g| is_integrated_gpu(g))
                        .map(|g| short_gpu_name(g));
                    if real.len() > 1 && discrete_name.is_some() {
                        // Hybrid: count BOTH adapters. The raw split
                        // is by display attachment, so identity is
                        // mapped through which adapter drives the
                        // display; when that cannot name both slots
                        // the split is unknown and only the busiest
                        // adapter is shown, never mislabelled.
                        let fmt_pct = |v: Option<f32>| {
                            v.map(|l| format!("{l:.0}%"))
                                .unwrap_or_else(|| "\u{2014}".into())
                        };
                        let (discrete_load, integrated_load, split_known) = gpu_split_presentation(
                            &hw.as_ref().map(|h| h.gpus.clone()).unwrap_or_default(),
                            &hw.as_ref()
                                .map(|h| h.display_gpus.clone())
                                .unwrap_or_default(),
                            &s,
                        );
                        if split_known {
                            Gauge {
                                label: "GPU LOAD".into(),
                                value: format!(
                                    "{} / {}",
                                    fmt_pct(discrete_load),
                                    fmt_pct(integrated_load)
                                ),
                                sub: format!(
                                    "discrete {} \u{00b7} integrated {}",
                                    discrete_name.clone().unwrap_or_default(),
                                    integrated_name.clone().unwrap_or_else(|| "display".into())
                                ),
                                fraction: discrete_load.map(|l| gauge_fraction(l, 0.0, 100.0)),
                                color: if discrete_load.is_some() {
                                    p.accent
                                } else {
                                    p.faint
                                },
                            }
                        } else {
                            Gauge {
                                label: "GPU LOAD".into(),
                                value: fmt_pct(s.gpu_load_percent),
                                sub: format!(
                                    "busiest adapter \u{00b7} split unknown ({} + {})",
                                    discrete_name.clone().unwrap_or_default(),
                                    integrated_name.clone().unwrap_or_else(|| "display".into())
                                ),
                                fraction: s.gpu_load_percent.map(|l| gauge_fraction(l, 0.0, 100.0)),
                                color: if s.gpu_load_percent.is_some() {
                                    p.accent
                                } else {
                                    p.faint
                                },
                            }
                        }
                    } else {
                        let featured = hw
                            .as_ref()
                            .and_then(|h| featured_gpu_with_display(&h.gpus, &h.display_gpus));
                        let name = featured
                            .as_deref()
                            .map(short_gpu_name)
                            .unwrap_or_else(|| "graphics".into());
                        match s.gpu_load_percent {
                            Some(l) => Gauge {
                                label: "GPU LOAD".into(),
                                value: format!("{l:.0}%"),
                                sub: name,
                                fraction: Some(gauge_fraction(l, 0.0, 100.0)),
                                color: p.accent,
                            },
                            None if real.is_empty() => Gauge {
                                label: "GPU".into(),
                                value: "Unknown".into(),
                                sub: "no GPU detected".into(),
                                fraction: None,
                                color: p.faint,
                            },
                            None => Gauge {
                                label: "GPU".into(),
                                value: "Not measured".into(),
                                sub: name,
                                fraction: None,
                                color: p.faint,
                            },
                        }
                    }
                }
                GaugeKind::Battery => {
                    let pct = s
                        .battery_percent
                        .or_else(|| hw.as_ref().and_then(|h| h.battery_percent));
                    let on_ac = s.on_ac.or_else(|| hw.as_ref().and_then(|h| h.on_ac));
                    let health = hw.as_ref().and_then(|h| h.battery_health);
                    Gauge {
                        label: "BATTERY".into(),
                        value: pct
                            .map(|b| format!("{b}%"))
                            .unwrap_or_else(|| "Unknown".into()),
                        sub: battery_gauge_sub(
                            on_ac,
                            s.discharge_watts,
                            s.charge_watts,
                            hw.as_ref().and_then(|h| h.discharge_watts),
                            hw.as_ref().and_then(|h| h.charge_watts),
                            pct,
                            hw.as_ref().and_then(|h| h.battery_full_mwh),
                            health,
                        ),
                        fraction: pct.map(|b| gauge_fraction(b as f32, 0.0, 100.0)),
                        color: match pct {
                            Some(b) if b <= 20 => p.danger,
                            Some(b) if b <= 40 => p.warning,
                            Some(_) => p.success,
                            None => p.faint,
                        },
                    }
                }
                GaugeKind::Display => {
                    let (hz, hz_max) = match hw {
                        Some(h) => (
                            h.display_current_hz,
                            h.display_rates_hz.iter().max().copied().unwrap_or(0),
                        ),
                        None => (0, 0),
                    };
                    Gauge {
                        label: "DISPLAY".into(),
                        value: if hz > 0 {
                            format!("{hz} Hz")
                        } else {
                            "Unknown".into()
                        },
                        sub: match hw {
                            Some(h) if h.display_width > 0 && h.display_height > 0 => {
                                format!("{} \u{00d7} {}", h.display_width, h.display_height)
                            }
                            _ if hz_max > 0 => format!("Panel max {hz_max} Hz"),
                            _ => "Display not reported".into(),
                        },
                        fraction: if hz > 0 && hz_max > 0 {
                            Some(gauge_fraction(hz as f32, 0.0, hz_max as f32))
                        } else {
                            None
                        },
                        color: p.accent,
                    }
                }
                GaugeKind::Ram => match s.ram_used_percent {
                    Some(r) => Gauge {
                        label: "RAM".into(),
                        value: format!("{r:.0}%"),
                        sub: match (s.ram_used_gb, s.ram_total_gb) {
                            (Some(u), Some(t)) => format!("{u:.1} / {t:.0} GB"),
                            _ => "Windows memory".into(),
                        },
                        fraction: Some(gauge_fraction(r, 0.0, 100.0)),
                        color: if r >= 90.0 {
                            p.danger
                        } else if r >= 60.0 {
                            p.warning
                        } else {
                            p.accent
                        },
                    },
                    None => Gauge {
                        label: "RAM".into(),
                        value: "Measuring".into(),
                        sub: "Windows memory".into(),
                        fraction: None,
                        color: p.faint,
                    },
                },
            }
        };
        let gauges = [make(plan[0]), make(plan[1]), make(plan[2]), make(plan[3])];
        let cols = if width >= 760.0 { 4 } else { 2 };
        let rows = 4 / cols;
        for row in 0..rows {
            if row > 0 {
                ui.add_space(G4);
            }
            // Flat stat cards: caps label, big value, one sub line, then
            // a full-width bar under the value it measures. Every card
            // shares the same y for label, value, sub and bar, so the
            // row reads on four straight lines, and every bar has the
            // same scale: the same percentage fills the same length in
            // every card, at any width.
            card_row(ui, &p, cols, H_STAT_CARD, G4, |ui, i| {
                let g = &gauges[row * cols + i];
                let r = ui.max_rect();
                let painter = ui.painter();
                theme::paint_left_centered(
                    painter,
                    r.left(),
                    r.top() + theme::STAT_LABEL_CY,
                    &g.label,
                    theme::font_id(F::Sb, 11.0),
                    p.dim,
                );
                // Big value shrinks to the card, elided only at
                // the floor size.
                theme::paint_shrunk_left(
                    ui,
                    painter,
                    r.left(),
                    r.top() + theme::STAT_VALUE_CY,
                    &g.value,
                    28.0,
                    16.0,
                    r.width(),
                    p.text,
                );
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(r.left(), r.top() + theme::STAT_SUB_TOP),
                        egui::vec2(r.width(), 16.0),
                    ),
                    &g.sub,
                    theme::font_id(F::Reg, 12.0),
                    p.dim,
                    false,
                );
                // Full-width flat bar below the sub line. No measured
                // fraction = a state dot on an empty track, never a
                // fake fill.
                let bar = theme::stat_bar_rect(r);
                painter.rect_filled(bar, theme::H_PROGRESS * 0.5, p.inset);
                painter.rect_stroke(bar, theme::H_PROGRESS * 0.5, Stroke::new(1.0_f32, p.border));
                match g.fraction {
                    Some(f) if f > 0.0 => {
                        let fill_w = (bar.width() * f.clamp(0.0, 1.0))
                            .max(theme::H_PROGRESS)
                            .min(bar.width());
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                bar.min,
                                egui::vec2(fill_w, theme::H_PROGRESS),
                            ),
                            theme::H_PROGRESS * 0.5,
                            g.color,
                        );
                    }
                    _ => {
                        painter.circle_filled(
                            egui::Pos2::new(bar.left() + theme::H_PROGRESS * 0.5, bar.center().y),
                            theme::H_PROGRESS * 0.5,
                            g.color,
                        );
                    }
                }
            });
        }
    }

    /// Live graph card + verified-values table card.
    fn graph_and_table(&mut self, ui: &mut egui::Ui, width: f32, side_by_side: bool) {
        let p = self.pal;
        // Choose the honest series: discharge watts on battery, else CPU
        // CPU load. Own readings only.
        let now = self.started.elapsed().as_secs_f64();
        // Series by recency: the freshest sample wins, so plugging in
        // moves the graph to the live series instead of pinning it to
        // an old one.
        let last_t = |b: &SampleBuffer| b.points.last().map(|pt| pt.0).unwrap_or(f64::MIN);
        let discharge_fresh =
            now - last_t(&self.discharge_samples) <= self.live_speed.fresh_window_secs();
        let use_discharge =
            discharge_fresh && last_t(&self.discharge_samples) >= last_t(&self.cpu_load_samples);
        let paused = self.live_speed == LiveUpdateSpeed::Paused;
        let (title, unit) = match (use_discharge, paused) {
            (true, false) => ("Live discharge", "W"),
            (true, true) => ("Discharge (paused)", "W"),
            (false, false) => ("Live CPU load", "%"),
            (false, true) => ("CPU load (paused)", "%"),
        };
        // Fixed 60 s window + stable zero-anchored axis + smoothed
        // resample, all computed once per frame from real samples.
        // The window end advances every animation frame, so the line
        // scrolls at constant speed between samples instead of
        // jumping twice a second.
        let dt = self
            .graph_last_frame
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.033)
            .min(0.25);
        self.graph_last_frame = Some(Instant::now());
        let buffer = if use_discharge {
            &self.discharge_samples
        } else {
            &self.cpu_load_samples
        };
        // Includes the interpolated left edge the line draws, so
        // the axis never clips its own first segment.
        let window_max = graph_window_max(buffer, now, GRAPH_WINDOW_SECS);
        let real_in_window = buffer
            .points
            .iter()
            .filter(|(t, _)| *t >= now - GRAPH_WINDOW_SECS && *t <= now)
            .count();
        let axis_hi = if use_discharge {
            self.graph_scale_discharge.update(window_max, dt)
        } else {
            self.graph_scale_cpu.update(window_max, dt)
        };
        let graph_pts = if real_in_window >= 2 {
            smooth_series(
                &graph_points_hold(
                    buffer,
                    now,
                    GRAPH_WINDOW_SECS,
                    axis_hi,
                    self.live_speed
                        .cadence()
                        .map(|d| d.as_secs_f64() + 0.5)
                        .unwrap_or(1.0),
                ),
                240,
            )
        } else {
            Vec::new()
        };
        let last_value = buffer.last();
        // A sample older than two cadences is Last, never Now.
        let last_stale = buffer
            .last_point()
            .map(|(t, _)| {
                now - t
                    > self
                        .live_speed
                        .cadence()
                        .map(|d| d.as_secs_f64() * 2.0 + 1.0)
                        .unwrap_or(3.0)
            })
            .unwrap_or(false);
        let graph_h = H_GRAPH_CARD;

        // Verified rows from report + drift, cached: at animation
        // cadence, re-parsing the same report lines every frame was
        // the dashboard's biggest per-frame allocation cost.
        let cache_key = {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut h = DefaultHasher::new();
            self.drift.hash(&mut h);
            if let Some(r) = &self.last_report {
                r.finished_at.hash(&mut h);
                r.verify.hash(&mut h);
            }
            h.finish()
        };
        if self
            .verify_cache
            .as_ref()
            .map(|(k, _, _, _)| *k != cache_key)
            .unwrap_or(true)
        {
            let mut rows: Vec<VerifyRow> = Vec::new();
            let mut drift_bad = 0usize;
            if !self.drift.is_empty() {
                let (drows, bad) = drift_rows(&self.drift);
                drift_bad = bad;
                rows.extend(drows);
            }
            if let Some(r) = &self.last_report {
                rows.extend(verify_rows(&r.verify));
            }
            let (applied, skipped) = order_verify_rows(rows);
            self.verify_cache = Some((cache_key, applied, skipped, drift_bad));
        }
        let (_, applied_rows, skipped_rows, drift_bad) = self.verify_cache.as_ref().unwrap();
        let drift_bad = *drift_bad;
        // Skim order: failures, then passes, then skipped grouped at the
        // bottom behind a count. Skipped desktop rows never dominate.
        let total_rows = applied_rows.len() + skipped_rows.len();
        let checked_count = self
            .last_report
            .as_ref()
            .map(|r| r.verify_checked)
            .filter(|c| *c > 0)
            .unwrap_or(applied_rows.len());
        // Borrow the cached rows: cloning them copied three strings
        // per shown row on every animation frame (measured 4.09 s vs
        // 20.8 ms per 200k frames expanded, 152 rows).
        enum DisplayRow<'a> {
            Row(&'a VerifyRow),
            SkippedHeader(usize),
        }
        let shown = if self.verify_expanded {
            total_rows + usize::from(!skipped_rows.is_empty())
        } else {
            applied_rows.len().min(theme::TABLE_ROWS_SHOWN) + 1
        };
        let mut display_rows: Vec<DisplayRow> = Vec::with_capacity(shown);
        if self.verify_expanded {
            display_rows.extend(applied_rows.iter().map(DisplayRow::Row));
            if !skipped_rows.is_empty() {
                display_rows.push(DisplayRow::SkippedHeader(skipped_rows.len()));
                display_rows.extend(skipped_rows.iter().map(DisplayRow::Row));
            }
        } else {
            display_rows.extend(
                applied_rows
                    .iter()
                    .take(theme::TABLE_ROWS_SHOWN)
                    .map(DisplayRow::Row),
            );
            if display_rows.is_empty() && !skipped_rows.is_empty() {
                display_rows.push(DisplayRow::SkippedHeader(skipped_rows.len()));
            }
        }
        let has_toggle = applied_rows.len() > theme::TABLE_ROWS_SHOWN || !skipped_rows.is_empty();
        // Card height snaps to whole table rows: header + column labels
        // + shown rows + toggle, never a row cut in half.
        let table_h = if total_rows == 0 {
            graph_h
        } else {
            PAD_CARD * 2.0
                + 20.0
                + G2
                + 24.0
                + display_rows.len() as f32 * theme::H_TABLE_ROW
                + if has_toggle { G2 + H_CTRL_SM } else { 0.0 }
        };
        let row_h = graph_h.max(table_h);
        let col_w = if side_by_side {
            (width - G4) / 2.0
        } else {
            width
        };

        let draw_graph = |ui: &mut egui::Ui, rect: egui::Rect| {
            ui.painter().add(theme::card_shape(rect, &p));
            let inner = rect.shrink(PAD_CARD);
            let painter = ui.painter();
            theme::paint_left_centered(
                painter,
                inner.left(),
                inner.top() + 8.0,
                title,
                theme::font_id(F::Sb, 14.0),
                p.text,
            );
            let now_label = match last_value {
                Some(v) if unit == "%" => {
                    format!(
                        "{} {v:.1}%",
                        if paused || last_stale { "Last" } else { "Now" }
                    )
                }
                Some(v) if !unit.is_empty() => {
                    format!(
                        "{} {v:.1} {unit}",
                        if paused || last_stale { "Last" } else { "Now" }
                    )
                }
                _ if paused => "Paused".to_string(),
                _ => "Collecting".to_string(),
            };
            theme::paint_elided(
                painter,
                egui::Rect::from_min_max(
                    egui::Pos2::new(inner.center().x, inner.top()),
                    egui::Pos2::new(inner.right(), inner.top() + 16.0),
                ),
                &now_label,
                theme::font_id(F::Reg, 12.0),
                p.dim,
                true,
            );
            let plot = egui::Rect::from_min_max(
                egui::Pos2::new(inner.left() + 40.0, inner.top() + 36.0),
                egui::Pos2::new(inner.right(), inner.bottom() - 24.0),
            );
            if graph_pts.len() >= 2 {
                theme::paint_graph(painter, plot, &p, &graph_pts);
                // One label per gridline from the stable axis (lo = 0).
                for i in 0..=3 {
                    let v = axis_hi * (i as f32 / 3.0);
                    let y = plot.bottom() - plot.height() * (i as f32 / 3.0);
                    theme::paint_elided(
                        painter,
                        egui::Rect::from_min_size(
                            egui::Pos2::new(inner.left(), y - 8.0),
                            egui::vec2(36.0, 16.0),
                        ),
                        &format!("{v:.0}{unit}"),
                        theme::font_id(F::Reg, 10.5),
                        p.faint,
                        true,
                    );
                }
            } else {
                // Designed collecting state: current value, progress dots,
                // plain words. No fake axis, no lone tick.
                theme::paint_graph(painter, plot, &p, &[]);
                let centre = plot.center();
                let big = match last_value {
                    Some(v) if unit == "%" => format!("{v:.1}%"),
                    Some(v) if !unit.is_empty() => format!("{v:.1} {unit}"),
                    _ => "No samples yet".to_string(),
                };
                theme::paint_centered(
                    painter,
                    egui::Pos2::new(centre.x, centre.y - 28.0),
                    &big,
                    theme::font_id(F::Sb, 26.0),
                    p.text,
                );
                for i in 0..3 {
                    painter.circle_filled(
                        egui::Pos2::new(centre.x - 16.0 + i as f32 * 16.0, centre.y + 4.0),
                        4.0,
                        if i < real_in_window.min(3) {
                            p.accent
                        } else {
                            p.border_strong
                        },
                    );
                }
                // Wrapped inside the plot, never past it: at the
                // narrowest side-by-side width the sentence is wider
                // than the plot, so it takes two centred lines in a
                // reserved 36 px box below the dots instead of
                // painting over the card edges.
                theme::paint_centered_wrapped(
                    painter,
                    theme::centered_wrapped_rect(
                        egui::Pos2::new(centre.x, centre.y + 34.0),
                        plot.width(),
                        36.0,
                    ),
                    if paused {
                        "Live updates are paused. Pick Normal or Low in Settings to resume."
                    } else if real_in_window == 0 {
                        "Collecting live samples from real readings only."
                    } else {
                        "Collecting live samples. The graph draws itself from real readings only."
                    },
                    theme::font_id(F::Reg, 12.0),
                    p.dim,
                    2,
                );
            }
            let left_label = "-60 s".to_string();
            theme::paint_elided(
                painter,
                egui::Rect::from_min_max(
                    egui::Pos2::new(plot.left(), inner.bottom() - 16.0),
                    egui::Pos2::new(plot.center().x, inner.bottom()),
                ),
                &left_label,
                theme::font_id(F::Reg, 10.5),
                p.faint,
                false,
            );
            theme::paint_elided(
                painter,
                egui::Rect::from_min_max(
                    egui::Pos2::new(plot.center().x, inner.bottom() - 16.0),
                    egui::Pos2::new(plot.right(), inner.bottom()),
                ),
                "Now",
                theme::font_id(F::Reg, 10.5),
                p.faint,
                true,
            );
        };

        let mut toggle_clicked = false;
        let draw_table = |ui: &mut egui::Ui, rect: egui::Rect, toggle: &mut bool| {
            ui.painter().add(theme::card_shape(rect, &p));
            let inner = rect.shrink(PAD_CARD);
            let painter = ui.painter();
            theme::paint_left_centered(
                painter,
                inner.left(),
                inner.top() + 8.0,
                "Verified values",
                theme::font_id(F::Sb, 14.0),
                p.text,
            );
            // Header badge only when true.
            // Drift wins the badge: a green passed count above red
            // drift rows would be the wrong skim read.
            let badge_text = if drift_bad > 0 {
                Some((format!("{drift_bad} drift"), p.warning))
            } else {
                match &self.last_report {
                    Some(r) if r.verify_checked > 0 && r.verify_ok == r.verify_checked => Some((
                        format!("{}/{} passed", r.verify_ok, r.verify_checked),
                        p.success,
                    )),
                    Some(r) if r.verify_checked > 0 => Some((
                        format!("{}/{} passed", r.verify_ok, r.verify_checked),
                        p.warning,
                    )),
                    _ => None,
                }
            };
            if let Some((text, color)) = badge_text {
                let font = theme::font_id(F::Sb, 11.0);
                let tw = theme::text_width(ui, &text, font.clone());
                let badge = egui::Rect::from_min_size(
                    egui::Pos2::new(inner.right() - tw - G4, inner.top() - 2.0),
                    egui::vec2(tw + G4, 20.0),
                );
                painter.rect_filled(badge, 10.0, theme::tint(&p, color));
                theme::paint_centered(painter, badge.center(), &text, font, color);
            }
            if total_rows == 0 {
                theme::paint_wrapped(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(inner.left(), inner.top() + 40.0),
                        egui::vec2(inner.width(), 64.0),
                    ),
                    "No verified values yet. Apply a mode and every power value is read back here, intended against actual. Check drift fills this table too.",
                    theme::font_id(F::Reg, 13.0),
                    p.dim,
                );
                return;
            }
            // Column headers.
            let cols = [
                (inner.left() + G1, inner.width() * 0.36 - G1, "PARAMETER"),
                (
                    inner.left() + inner.width() * 0.38,
                    inner.width() * 0.26,
                    "INTENDED",
                ),
                (
                    inner.left() + inner.width() * 0.66,
                    inner.width() * 0.26,
                    "ACTUAL",
                ),
                (
                    inner.left() + inner.width() * 0.94,
                    inner.width() * 0.06,
                    "",
                ),
            ];
            let hy = inner.top() + 28.0;
            for (x, w, label) in cols {
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_size(egui::Pos2::new(x, hy), egui::vec2(w, 16.0)),
                    label,
                    theme::font_id(F::Sb, 10.5),
                    p.faint,
                    false,
                );
            }
            painter.line_segment(
                [
                    egui::Pos2::new(inner.left(), hy + 20.0),
                    egui::Pos2::new(inner.right(), hy + 20.0),
                ],
                Stroke::new(1.0_f32, p.border),
            );
            let mut y = hy + 24.0;
            for display in &display_rows {
                let row = match display {
                    DisplayRow::SkippedHeader(count) => {
                        theme::paint_elided(
                            painter,
                            egui::Rect::from_min_size(
                                egui::Pos2::new(inner.left() + G1, y),
                                egui::vec2(inner.width() - G1, theme::H_TABLE_ROW),
                            ),
                            &format!("Skipped on this machine · {count}"),
                            theme::font_id(F::Sb, 11.5),
                            p.faint,
                            false,
                        );
                        y += theme::H_TABLE_ROW;
                        continue;
                    }
                    DisplayRow::Row(row) => row,
                };
                let row_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(inner.left(), y),
                    egui::vec2(inner.width(), theme::H_TABLE_ROW),
                );
                if row.ok == Some(false) {
                    painter.rect_filled(row_rect, 6.0, theme::tint(&p, p.warning));
                }
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(cols[0].0, y),
                        egui::vec2(cols[0].1 - G2, theme::H_TABLE_ROW),
                    ),
                    &row.parameter,
                    theme::font_id(F::Med, 12.5),
                    p.text,
                    false,
                );
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(cols[1].0, y),
                        egui::vec2(cols[1].1, theme::H_TABLE_ROW),
                    ),
                    &row.intended,
                    theme::font_id(F::Reg, 12.5),
                    p.dim,
                    false,
                );
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(cols[2].0, y),
                        egui::vec2(cols[2].1, theme::H_TABLE_ROW),
                    ),
                    &row.actual,
                    theme::font_id(F::Reg, 12.5),
                    if row.ok == Some(false) {
                        p.warning
                    } else {
                        p.dim
                    },
                    false,
                );
                let (glyph, color) = match row.ok {
                    Some(true) => (icons::CHECK_CIRCLE, p.success),
                    Some(false) => (icons::WARNING_CIRCLE, p.warning),
                    None => (icons::INFO, p.faint),
                };
                theme::paint_centered(
                    painter,
                    egui::Pos2::new(cols[3].0 + cols[3].1 * 0.5, y + theme::H_TABLE_ROW * 0.5),
                    glyph,
                    theme::icon_font(16.0),
                    color,
                );
                y += theme::H_TABLE_ROW;
            }
            // Expand / collapse toggle, always real. The count is the
            // checked count from the report, never the raw line count:
            // a desktop checks 26 values and skips 4, not "30 values".
            if has_toggle {
                let toggle_label = if self.verify_expanded {
                    "Show fewer".to_string()
                } else if skipped_rows.is_empty() {
                    format!("Show all {checked_count} checked")
                } else {
                    format!(
                        "Show all {checked_count} checked · {} skipped",
                        skipped_rows.len()
                    )
                };
                let btn_w =
                    theme::text_width(ui, &toggle_label, theme::font_id(F::Med, 12.5)) + G5 * 2.0;
                let btn_rect = egui::Rect::from_min_size(
                    egui::Pos2::new(inner.left(), y + G2),
                    egui::vec2(btn_w.min(inner.width()), H_CTRL_SM),
                );
                let resp = ui.interact(
                    btn_rect,
                    ui.id().with("verify-toggle"),
                    egui::Sense::click(),
                );
                let painter = ui.painter();
                painter.rect_filled(
                    btn_rect,
                    R_CTRL,
                    if resp.hovered() { p.hover } else { p.raised },
                );
                painter.rect_stroke(btn_rect, R_CTRL, Stroke::new(1.0_f32, p.border));
                theme::focus_ring(painter, btn_rect, R_CTRL, resp.has_focus(), &p);
                // Painted label only before: screen readers got an
                // unnamed button. Name it with its action label,
                // like every theme button.
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, toggle_label.clone())
                });
                theme::scroll_focus_into_view(&resp);
                theme::paint_elided(
                    painter,
                    btn_rect.shrink2(egui::vec2(G5, 0.0)),
                    &toggle_label,
                    theme::font_id(F::Med, 12.5),
                    p.text,
                    false,
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    *toggle = true;
                }
            }
        };

        if side_by_side {
            let (row_rect, _) =
                ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
            // Equal height always: both cards end on the same line,
            // expanded table included (the plot simply gets taller).
            draw_graph(
                ui,
                egui::Rect::from_min_size(row_rect.min, egui::vec2(col_w, row_h)),
            );
            draw_table(
                ui,
                egui::Rect::from_min_size(
                    egui::Pos2::new(row_rect.left() + col_w + G4, row_rect.top()),
                    egui::vec2(col_w, row_h),
                ),
                &mut toggle_clicked,
            );
        } else {
            let (gr, _) = ui.allocate_exact_size(egui::vec2(width, graph_h), egui::Sense::hover());
            draw_graph(ui, gr);
            ui.add_space(G3);
            let (tr, _) = ui.allocate_exact_size(egui::vec2(width, table_h), egui::Sense::hover());
            draw_table(ui, tr, &mut toggle_clicked);
        }
        if toggle_clicked {
            self.verify_expanded = !self.verify_expanded;
        }
    }
}

// ---------------------------------------------------------------- live log
impl App {
    fn log_page(&mut self, ui: &mut egui::Ui) {
        // Same content right edge as the scroll pages: reserve the
        // scrollbar gutter instead of running 16 px wider. A child
        // Ui with a capped max_rect is what actually constrains
        // available_width; set_width alone does not.
        let size = egui::vec2(
            (ui.available_width() - theme::SCROLL_GUTTER).max(0.0),
            ui.available_height(),
        );
        ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
            self.log_page_inner(ui);
        });
    }

    fn log_page_inner(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        // View model, cached: filtering lowercases every log line and
        // sectioning scans the log, neither may run per frame. Keyed
        // by log sequence (length alone went stale at the 2000 cap),
        // filter, level, expanded set and measured width.
        let filtering = !self.log_filter.is_empty() || self.log_level_filter.is_some();
        let expanded_hash = {
            let mut h: u64 = 0xcbf29ce484222325;
            let mut keys: Vec<u64> = self.log_toggled.iter().copied().collect();
            keys.sort_unstable();
            for k in keys {
                h = (h ^ k).wrapping_mul(0x100000001b3);
            }
            h
        };
        let inner_w = (ui.available_width() - PAD_INSET * 2.0).max(200.0);
        let width_key = inner_w.round() as i32;
        let cache_hit = self
            .log_rows_cache
            .as_ref()
            .map(|c| {
                c.seq == self.log_seq
                    && c.filter == self.log_filter
                    && c.level == self.log_level_filter
                    && c.expanded_hash == expanded_hash
                    && c.width_key == width_key
            })
            .unwrap_or(false);
        if !cache_hit {
            let filter = self.log_filter.to_ascii_lowercase();
            let mut counts = [0usize; 4];
            for l in &self.log {
                counts[match l.level {
                    LogLevel::Info => 0,
                    LogLevel::Ok => 1,
                    LogLevel::Warn => 2,
                    LogLevel::Error => 3,
                }] += 1;
            }
            let sections = log_sections(&self.log);
            let mut rows: Vec<LogRow> = Vec::new();
            if filtering {
                // A filter means "show me matches": flat, no headers
                // hiding the very lines being searched for.
                for (i, l) in self.log.iter().enumerate() {
                    if (filter.is_empty() || l.text.to_ascii_lowercase().contains(&filter))
                        && self.log_level_filter.map(|f| f == l.level).unwrap_or(true)
                    {
                        rows.push(LogRow::Line(i));
                    }
                }
            } else {
                for (si, section) in sections.iter().enumerate() {
                    rows.push(LogRow::Header(si));
                    let open = !section.group.starts_collapsed()
                        ^ self.log_toggled.contains(&self.log[section.start].seq);
                    if open {
                        for i in section.start..section.start + section.len {
                            rows.push(LogRow::Line(i));
                        }
                    }
                }
            }
            // Row heights measured with the real font at the exact
            // painted text width (inner minus scrollbar gutter,
            // row shrink, time, chip and gaps). Estimating lines
            // from character count under-measured word-wrapped
            // rows, so wrapped text overlapped the next row; the
            // painted row also used the full inner width, running
            // text under the scrollbar handle. Both now share
            // theme::log_text_width. Measured once per cache
            // rebuild, never per frame.
            let text_w = theme::log_text_width(inner_w, LOG_TIME_W, LOG_CHIP_W).max(80.0);
            let mono = theme::font_id(F::Mono, 12.5);
            let mut offsets = Vec::with_capacity(rows.len() + 1);
            offsets.push(0.0f32);
            for row in &rows {
                let h = match row {
                    LogRow::Header(_) => LOG_HEADER_H,
                    LogRow::Line(i) => {
                        let text_h =
                            theme::wrapped_height(ui, &self.log[*i].text, mono.clone(), text_w);
                        // Row shrink is 3 px top and bottom.
                        (text_h + 6.0).max(20.0)
                    }
                };
                offsets.push(offsets.last().unwrap() + h);
            }
            self.log_rows_cache = Some(LogRowsCache {
                seq: self.log_seq,
                filter: self.log_filter.clone(),
                level: self.log_level_filter,
                expanded_hash,
                width_key,
                rows,
                sections,
                counts,
                offsets,
            });
        }
        let level_counts = self.log_rows_cache.as_ref().unwrap().counts;
        let counts = [
            (None, "All", self.log.len(), p.text),
            (Some(LogLevel::Info), "Info", level_counts[0], p.dim),
            (Some(LogLevel::Ok), "OK", level_counts[1], p.success),
            (Some(LogLevel::Warn), "Warn", level_counts[2], p.warning),
            (Some(LogLevel::Error), "Error", level_counts[3], p.danger),
        ];
        // Two deliberate toolbar rows, never a wrapped one: filter and
        // level chips first, then Follow and Copy with Clear alone at
        // the right edge. Every control is H_CTRL tall and centred, the
        // filter box takes exactly the width the chips leave, and both
        // rows end flush with the log card below at any window width.
        let toolbar_w = ui.available_width();
        let chip_font = theme::font_id(F::Med, 12.5);
        let chip_texts: Vec<String> = counts
            .iter()
            .map(|(_, label, count, _)| format!("{label} \u{b7} {count}"))
            .collect();
        let chip_widths: Vec<f32> = chip_texts
            .iter()
            .map(|text| theme::text_width(ui, text, chip_font.clone()) + G3 * 2.0)
            .collect();
        let chips_w: f32 = chip_widths.iter().sum::<f32>() + G2 * (counts.len() - 1) as f32;
        // Narrow (small window, large text): filter plus chips no
        // longer fit one row and the chips painted past the right
        // edge. Stack instead: filter full width, chips on their
        // own row under it, both flush left and right.
        let stacked = toolbar_w < chips_w + 180.0;
        let filter_w = if stacked {
            toolbar_w
        } else {
            theme::log_filter_width(toolbar_w, chips_w)
        };
        let divider = |ui: &mut egui::Ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 20.0), egui::Sense::hover());
            ui.painter().line_segment(
                [rect.center_top(), rect.center_bottom()],
                Stroke::new(1.0_f32, p.border),
            );
        };
        let mut toolbar_row = |ui: &mut egui::Ui| {
            // Stacked rows keep one G2 gap between filter and chips.
            ui.spacing_mut().item_spacing = egui::vec2(0.0, if stacked { G2 } else { 0.0 });
            // Hand-painted field surface in the app palette: the stock
            // TextEdit frame follows egui visuals, which the OS theme
            // can reset, leaving a white box in the dark theme.
            let (field_rect, _) = ui.allocate_exact_size(
                egui::vec2(filter_w, theme::H_LOG_TOOLBAR_ROW),
                egui::Sense::hover(),
            );
            theme::inset_surface(ui.painter(), field_rect, R_CTRL, &p, p.inset, p.border);
            let mut field = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(field_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let edit = egui::TextEdit::singleline(&mut self.log_filter)
                .hint_text("Filter log... (Ctrl+F)")
                .desired_width(filter_w)
                .frame(false)
                .text_color(p.text)
                .font(theme::font_id(F::Reg, 13.5))
                .margin(egui::Margin::symmetric(G3, G2));
            let field_resp = field.add_sized([filter_w, theme::H_LOG_TOOLBAR_ROW], edit);
            if self.focus_log_filter {
                // Ctrl+F landed here: take the cursor and select any
                // term already typed, so typing starts a new search
                // instead of appending to the old one.
                self.focus_log_filter = false;
                field_resp.request_focus();
                if let Some(mut state) =
                    egui::widgets::text_edit::TextEditState::load(ui.ctx(), field_resp.id)
                {
                    let len = self.log_filter.chars().count();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(len),
                        )));
                    state.store(ui.ctx(), field_resp.id);
                }
            }
            field_resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Filter log")
            });
            theme::focus_ring(ui.painter(), field_rect, R_CTRL, field_resp.has_focus(), &p);
            if !stacked {
                ui.add_space(G3);
                divider(ui);
                ui.add_space(G3);
            }
            for (idx, (level, _, _, color)) in counts.iter().enumerate() {
                if idx > 0 {
                    ui.add_space(G2);
                }
                let selected = self.log_level_filter == *level;
                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(chip_widths[idx], theme::H_LOG_TOOLBAR_ROW),
                    egui::Sense::click(),
                );
                let painter = ui.painter();
                let radius = theme::H_LOG_TOOLBAR_ROW * 0.5;
                painter.rect_filled(
                    rect,
                    radius,
                    if selected {
                        theme::tint(&p, *color)
                    } else {
                        p.raised
                    },
                );
                painter.rect_stroke(
                    rect,
                    radius,
                    Stroke::new(
                        if selected { 1.5_f32 } else { 1.0_f32 },
                        if selected {
                            color.gamma_multiply(0.6)
                        } else {
                            p.border
                        },
                    ),
                );
                theme::focus_ring(painter, rect, radius, resp.has_focus(), &p);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::RadioButton,
                        true,
                        selected,
                        format!("Show {} log lines", chip_texts[idx]),
                    )
                });
                theme::paint_centered(
                    painter,
                    rect.center(),
                    &chip_texts[idx],
                    chip_font.clone(),
                    if selected { *color } else { p.dim },
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.log_level_filter = if self.log_level_filter == *level && level.is_some() {
                        None
                    } else {
                        *level
                    };
                }
            }
        };
        if stacked {
            ui.horizontal_wrapped(|ui| toolbar_row(ui));
        } else {
            ui.horizontal(|ui| toolbar_row(ui));
        }
        ui.add_space(G2);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            let follow_w = theme::text_width(ui, "Follow", theme::font_id(F::Med, 13.5));
            let left_w = follow_w + G2 + theme::W_SWITCH + G3 + 1.0 + G3 + theme::W_LOG_ACTION;
            ui.label(theme::rt("Follow", F::Med, 13.5, p.dim));
            ui.add_space(G2);
            theme::switch(
                ui,
                &p,
                "log-follow",
                "Follow the live log",
                &mut self.log_follow,
                true,
                self.reduced_motion,
            );
            ui.add_space(G3);
            divider(ui);
            ui.add_space(G3);
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Secondary,
                Some(icons::COPY),
                "Copy",
                theme::W_LOG_ACTION,
                theme::H_LOG_TOOLBAR_ROW,
                true,
            )
            .on_hover_text("Copy the visible log")
            .clicked()
            {
                let text = self.visible_log_text();
                let count = text.lines().count();
                ui.ctx().copy_text(text);
                self.toast(format!("Log copied ({count} lines)."), true);
            }
            ui.add_space(theme::log_actions_spacer(toolbar_w, left_w));
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Secondary,
                Some(icons::TRASH),
                "Clear",
                theme::W_LOG_ACTION,
                theme::H_LOG_TOOLBAR_ROW,
                true,
            )
            .on_hover_text("Clear the log")
            .clicked()
            {
                self.log.clear();
                self.log_toggled.clear();
                self.log_seq += 1;
                self.diag_dirty = true;
            }
        });
        ui.add_space(G3);
        let rows_len = self
            .log_rows_cache
            .as_ref()
            .map(|c| c.rows.len())
            .unwrap_or(0);
        let avail_h = ui.available_height().max(160.0);
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, avail_h), egui::Sense::hover());
        theme::inset_surface(ui.painter(), rect, R_CARD, &p, p.inset, p.inset_border);
        let inner = rect.shrink(PAD_INSET);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(ui.clip_rect().intersect(inner));
        if self.log.is_empty() || rows_len == 0 {
            let msg = if self.log.is_empty() {
                "Log is empty."
            } else {
                "No log line matches the filter."
            };
            theme::paint_centered(
                child.painter(),
                inner.center(),
                msg,
                theme::font_id(F::Reg, 14.0),
                p.faint,
            );
            return;
        }
        // Virtualized by viewport over cached prefix heights: with
        // 2000 lines and every section open, only the rows on screen
        // are laid out. Text wraps inside the card; there is no
        // horizontal scroll and no 300-line wall by default.
        let mut toggle: Option<u64> = None;
        egui::ScrollArea::vertical()
            .id_salt("live-log")
            .stick_to_bottom(self.log_follow)
            .show_viewport(&mut child, |ui, viewport| {
                let cache = self.log_rows_cache.as_ref().unwrap();
                let total_h = *cache.offsets.last().unwrap_or(&0.0);
                // Rows end before the reserved scrollbar gutter,
                // exactly where the height measurement assumed.
                let row_w = (inner.width() - theme::SCROLL_GUTTER).max(0.0);
                ui.set_width(row_w);
                ui.set_height(total_h);
                let origin = ui.min_rect().min;
                let first = cache
                    .offsets
                    .partition_point(|&y| y < viewport.min.y)
                    .saturating_sub(1);
                let last = cache
                    .offsets
                    .partition_point(|&y| y < viewport.max.y)
                    .min(cache.rows.len());
                for idx in first..last {
                    let y = origin.y + cache.offsets[idx];
                    let h = cache.offsets[idx + 1] - cache.offsets[idx];
                    let row_rect =
                        egui::Rect::from_min_size(egui::pos2(origin.x, y), egui::vec2(row_w, h));
                    match cache.rows[idx] {
                        LogRow::Header(si) => {
                            let section = &cache.sections[si];
                            let open = !section.group.starts_collapsed()
                                ^ self.log_toggled.contains(&self.log[section.start].seq);
                            let resp = ui.interact(
                                row_rect.shrink2(egui::vec2(0.0, 3.0)),
                                ui.id().with(("log-section", self.log[section.start].seq)),
                                egui::Sense::click(),
                            );
                            let bar = row_rect.shrink2(egui::vec2(0.0, 3.0));
                            let painter = ui.painter();
                            painter.rect_filled(
                                bar,
                                8.0,
                                if resp.hovered() { p.hover } else { p.raised },
                            );
                            painter.rect_stroke(bar, 8.0, Stroke::new(1.0_f32, p.border));
                            theme::focus_ring(painter, bar, 8.0, resp.has_focus(), &p);
                            resp.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::CollapsingHeader,
                                    true,
                                    open,
                                    format!(
                                        "{} section, {} lines{}",
                                        section.group.label(),
                                        section.len,
                                        if section.errors + section.warnings > 0 {
                                            format!(
                                                ", {} errors, {} warnings",
                                                section.errors, section.warnings
                                            )
                                        } else {
                                            String::new()
                                        }
                                    ),
                                )
                            });
                            let cy = bar.center().y;
                            theme::paint_centered(
                                painter,
                                egui::pos2(bar.min.x + G3 + 8.0, cy),
                                if open {
                                    icons::CARET_DOWN
                                } else {
                                    icons::CARET_RIGHT
                                },
                                theme::font_id(F::Reg, 16.0),
                                p.dim,
                            );
                            let label_x = bar.min.x + G3 + 16.0 + G2;
                            let label = section.group.label();
                            let label_w = theme::text_width(ui, label, theme::font_id(F::Sb, 13.5));
                            painter.text(
                                egui::pos2(label_x, cy),
                                egui::Align2::LEFT_CENTER,
                                label,
                                theme::font_id(F::Sb, 13.5),
                                p.text,
                            );
                            // Summary, then severity counts pinned right.
                            let mut right = bar.max.x - G3;
                            for (n, word, color) in [
                                (section.errors, "errors", p.danger),
                                (section.warnings, "warnings", p.warning),
                            ] {
                                if n > 0 {
                                    let t = format!("{n} {word}");
                                    let w = theme::text_width(ui, &t, theme::font_id(F::Sb, 12.0));
                                    painter.text(
                                        egui::pos2(right, cy),
                                        egui::Align2::RIGHT_CENTER,
                                        &t,
                                        theme::font_id(F::Sb, 12.0),
                                        color,
                                    );
                                    right -= w + G3;
                                }
                            }
                            let summary_x = label_x + label_w + G3;
                            if summary_x < right - G2 {
                                // Elided inside the space the counts
                                // leave: a long summary used to paint
                                // over the counts and past the bar.
                                theme::paint_elided(
                                    painter,
                                    egui::Rect::from_min_max(
                                        egui::pos2(summary_x, bar.top()),
                                        egui::pos2(right - G2, bar.bottom()),
                                    ),
                                    &section.summary,
                                    theme::font_id(F::Reg, 12.5),
                                    p.dim,
                                    false,
                                );
                            }
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                toggle = Some(self.log[section.start].seq);
                            }
                        }
                        LogRow::Line(i) => {
                            let line = &self.log[i];
                            let (label, color) = match line.level {
                                LogLevel::Info => ("INFO", p.dim),
                                LogLevel::Ok => ("OK", p.success),
                                LogLevel::Warn => ("WARN", p.warning),
                                LogLevel::Error => ("ERROR", p.danger),
                            };
                            // Zebra inside long sections so the eye
                            // keeps its row; severity tint wins.
                            if line.level == LogLevel::Warn || line.level == LogLevel::Error {
                                ui.painter()
                                    .rect_filled(row_rect, 6.0, theme::tint(&p, color));
                            } else if i % 2 == 1 {
                                ui.painter().rect_filled(row_rect, 6.0, p.raised);
                            }
                            let mut row = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(row_rect.shrink2(egui::vec2(G2, 3.0)))
                                    .layout(egui::Layout::left_to_right(egui::Align::Min)),
                            );
                            row.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                            let (time_rect, _) = row.allocate_exact_size(
                                egui::vec2(LOG_TIME_W, 16.0),
                                egui::Sense::hover(),
                            );
                            theme::paint_centered(
                                row.painter(),
                                time_rect.center(),
                                &elapsed_label(line.at_secs),
                                theme::font_id(F::Mono, 11.5),
                                p.faint,
                            );
                            let (chip, _) = row.allocate_exact_size(
                                egui::vec2(LOG_CHIP_W, 16.0),
                                egui::Sense::hover(),
                            );
                            row.painter().rect_filled(chip, 8.0, theme::tint(&p, color));
                            theme::paint_centered(
                                row.painter(),
                                chip.center(),
                                label,
                                theme::font_id(F::Sb, 10.5),
                                color,
                            );
                            row.add(
                                egui::Label::new(theme::rt(
                                    &line.text,
                                    F::Mono,
                                    12.5,
                                    if line.level == LogLevel::Info {
                                        p.text
                                    } else {
                                        color
                                    },
                                ))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                            );
                        }
                    }
                }
            });
        if let Some(seq) = toggle {
            if !self.log_toggled.remove(&seq) {
                self.log_toggled.insert(seq);
            }
        }
    }

    fn visible_log_text(&self) -> String {
        let filtering = !self.log_filter.is_empty() || self.log_level_filter.is_some();
        if filtering {
            let filter = self.log_filter.to_ascii_lowercase();
            return self
                .log
                .iter()
                .filter(|l| {
                    (filter.is_empty() || l.text.to_ascii_lowercase().contains(&filter))
                        && self.log_level_filter.map(|f| f == l.level).unwrap_or(true)
                })
                .map(|l| format!("[{}] {}", elapsed_label(l.at_secs), l.text))
                .collect::<Vec<_>>()
                .join("\n");
        }
        // Unfiltered copy keeps the grouping the page shows, with
        // every line present: collapsed on screen, complete on copy.
        let mut out = String::new();
        for section in log_sections(&self.log) {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!(
                "== {} - {} ==\n",
                section.group.label(),
                section.summary
            ));
            for line in &self.log[section.start..section.start + section.len] {
                out.push_str(&format!(
                    "[{}] {}\n",
                    elapsed_label(line.at_secs),
                    line.text
                ));
            }
        }
        out.trim_end().to_string()
    }
}

// ---------------------------------------------------------------- settings
impl App {
    /// Apps on GPU: the user adds an exe, sees its real icon, and
    /// picks Smart / Discrete / Integrated / Default. Smart is the
    /// standard choice: discrete in Maximum plugged in, integrated
    /// on battery so the discrete GPU can sleep. The preference is
    /// written on mode apply and read by Windows at app launch, so
    /// the app must restart to move GPUs; Launch and Restart here
    /// make that one click. Some apps choose their own GPU and may
    /// ignore the preference; that limit is named, never hidden.
    fn gpu_apps_card(&mut self, ui: &mut egui::Ui) {
        // Adapter verdicts refresh in the background (passive PDH
        // counters, no GPU wake), at most every 10 s.
        if let Some(rx) = &self.gpu_verdict_rx {
            match rx.try_recv() {
                Ok(verdicts) => {
                    self.gpu_verdicts = verdicts;
                    self.gpu_verdict_at = Some(Instant::now());
                    self.gpu_verdict_rx = None;
                    self.gpu_verdict_started = None;
                }
                Err(TryRecvError::Disconnected) => {
                    // Worker died: clear so refresh can retry in
                    // 10 s instead of wedging stale for the session.
                    self.gpu_verdict_at = Some(Instant::now());
                    self.gpu_verdict_rx = None;
                    self.gpu_verdict_started = None;
                }
                Err(TryRecvError::Empty) => {
                    // Hung verdict worker: abandon it after 15 s and
                    // clear the displayed verdicts instead of showing
                    // a pre-transition GPU as current forever. The
                    // late result lands on a dropped receiver. This
                    // lives with the verdict poll itself: it used to
                    // sit in poll_update's install-empty arm, where
                    // it only ran during an update download.
                    if self
                        .gpu_verdict_started
                        .is_some_and(|at| at.elapsed() > Duration::from_secs(15))
                    {
                        self.gpu_verdict_rx = None;
                        self.gpu_verdict_started = None;
                        self.gpu_verdicts.clear();
                        self.gpu_verdict_at = Some(Instant::now());
                    }
                }
            }
        }
        let stale = self
            .gpu_verdict_at
            .map(|at| at.elapsed() >= Duration::from_secs(10))
            .unwrap_or(true);
        if stale && self.gpu_verdict_rx.is_none() && !self.cfg.gpu_apps.is_empty() {
            let apps = self.cfg.gpu_apps.clone();
            let (tx, rx) = channel();
            self.gpu_verdict_rx = Some(rx);
            self.gpu_verdict_started = Some(Instant::now());
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let verdicts = apps
                    .iter()
                    .map(|app| {
                        (
                            app.path.clone(),
                            platform::gpu_app_running_verdict(&app.path),
                        )
                    })
                    .collect();
                let _ = tx.send(verdicts);
                ctx.request_repaint();
            });
        }
        let p = self.pal;
        // Mutations wait while an update is installing/reopening:
        // the exe is mid-swap and settings saved now would race
        // the relaunched copy.
        // A background app restart also gates Launch/Restart: the
        // worker closing the target must not race a manual launch
        // into duplicate starts.
        let busy = self.busy || self.update_phase.installing() || self.notice_rx.is_some();
        let has_discrete = self.hw.as_ref().map(|h| h.has_discrete_gpu());
        let mut add_clicked = false;
        let mut remove_at: Option<usize> = None;
        let mut launch_at: Option<usize> = None;
        let mut restart_at: Option<usize> = None;
        let mut choice_at: Option<usize> = None;
        theme::card(ui, &p, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            theme::card_title(
                ui,
                &p,
                icons::GRAPHICS_CARD,
                "Apps on GPU",
                "Smart: discrete in Maximum plugged in, integrated on battery.",
            );
            ui.add_space(CARD_HEADER_GAP);
            match has_discrete {
                Some(false) => {
                    wrapped_note(ui,
                        "This machine has one GPU, so there is nothing to choose. Apps already run on it.",
                        13.0,
                        p.dim,
                    );
                    ui.add_space(G2);
                }
                None => {
                    wrapped_note(ui, "Scanning this machine for its GPUs...", 13.0, p.dim);
                    ui.add_space(G2);
                }
                Some(true) => {}
            }
            if self.cfg.gpu_apps.is_empty() {
                wrapped_note(
                    ui,
                    "No apps added yet. Add a game or editor exe, or drag it onto this window.",
                    13.0,
                    p.dim,
                );
                ui.add_space(G3);
            }
            let choices_enabled = !busy && has_discrete == Some(true);
            for index in 0..self.cfg.gpu_apps.len() {
                if index > 0 {
                    ui.add_space(G2);
                    let width = ui.available_width();
                    let (line, _) =
                        ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(line, 0.0, p.border);
                    ui.add_space(G2);
                }
                let app = self.cfg.gpu_apps[index].clone();
                let (exists, running, readback) = self.gpu_app_status_cached(&app.path);
                let exists = exists || self.demo_seed;
                // Real exe icon, extracted once and cached. No icon in
                // the exe means a plain placeholder, never a fake one.
                if !self.gpu_app_icons.contains_key(&app.path) {
                    let texture = platform::exe_icon_rgba(std::path::Path::new(&app.path)).map(
                        |(w, h, rgba)| {
                            self.ctx.load_texture(
                                format!("gpu-app-icon-{index}"),
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [w as usize, h as usize],
                                    &rgba,
                                ),
                                egui::TextureOptions::LINEAR,
                            )
                        },
                    );
                    self.gpu_app_icons.insert(app.path.clone(), texture);
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G3, 0.0);
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                    match self.gpu_app_icons.get(&app.path) {
                        Some(Some(texture)) => {
                            ui.painter().image(
                                texture.id(),
                                icon_rect,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                        }
                        _ => {
                            theme::raised_surface(
                                ui.painter(),
                                icon_rect,
                                R_CTRL,
                                &p,
                                p.inset,
                                p.border,
                                0.0,
                            );
                            theme::paint_centered(
                                ui.painter(),
                                icon_rect.center(),
                                icons::APP_WINDOW,
                                theme::icon_font(20.0),
                                p.dim,
                            );
                        }
                    }
                    ui.vertical(|ui| {
                        // Row spacing is G3 on both sides of this
                        // column: icon + G3 + text + G3 + Remove
                        // fills the card inner width exactly.
                        // Subtracting G2 here ran the row 4 px past
                        // the card edge.
                        let text_w = ui.available_width() - 92.0 - G3;
                        ui.set_width(text_w.max(120.0));
                        let (name_rect, _) = ui.allocate_exact_size(
                            egui::vec2(text_w.max(120.0), 20.0),
                            egui::Sense::hover(),
                        );
                        theme::paint_elided(
                            ui.painter(),
                            name_rect,
                            &app.display_name(),
                            theme::font_id(F::Sb, 15.0),
                            p.text,
                            false,
                        );
                        let (path_rect, _) = ui.allocate_exact_size(
                            egui::vec2(text_w.max(120.0), 18.0),
                            egui::Sense::hover(),
                        );
                        theme::paint_elided(
                            ui.painter(),
                            path_rect,
                            if exists {
                                &app.path
                            } else {
                                "Not found. Moved or deleted; remove it or add it again."
                            },
                            theme::font_id(F::Reg, 12.5),
                            if exists { p.dim } else { p.warning },
                            false,
                        );
                    });
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::TRASH),
                        "Remove",
                        92.0,
                        H_CTRL_SM,
                        !busy,
                    )
                    .clicked()
                    {
                        remove_at = Some(index);
                    }
                });
                ui.add_space(G2);
                // Four equal choices spanning the exact card width,
                // same geometry as every other segmented row.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                    let btn_w = (ui.available_width() - G2 * 3.0) / 4.0;
                    for (value, label) in [
                        (0, "Smart"),
                        (1, "Discrete"),
                        (2, "Integrated"),
                        (3, "Default"),
                    ] {
                        if theme::button_choice(
                            ui,
                            &p,
                            label,
                            &format!("GPU for {}: {label}", app.display_name()),
                            btn_w,
                            H_CTRL_SM,
                            choices_enabled,
                            app.preference == value,
                        )
                        .clicked()
                        {
                            self.cfg.gpu_apps[index].preference = value;
                            choice_at = Some(index);
                        }
                    }
                });
                ui.add_space(G2);
                // Readback: what Windows actually holds for this
                // exe right now, never a promise. Running apps
                // keep their GPU until a real restart (tray quit).
                let status = match readback {
                    Some(pref) => format!(
                        "Windows preference now: {} ({pref}){}",
                        gpu_pref_label(pref),
                        if running {
                            " \u{b7} app is running, restart it to move GPU"
                        } else {
                            ""
                        }
                    ),
                    None => format!(
                        "Windows preference now: none (system default){}",
                        if running {
                            " \u{b7} app is running, restart it to move GPU"
                        } else {
                            ""
                        }
                    ),
                };
                wrapped_note(ui, &status, 12.5, p.dim);
                if running {
                    let verdict = self
                        .gpu_verdicts
                        .iter()
                        .find(|(path, _)| path == &app.path)
                        .map(|(_, v)| v.label())
                        .unwrap_or("measuring...");
                    wrapped_note(ui, &format!("Running on: {verdict}"), 12.5, p.dim);
                }
                ui.add_space(G2);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                    let btn_w = (ui.available_width() - G2) / 2.0;
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::PLAY),
                        "Launch",
                        btn_w,
                        H_CTRL_SM,
                        !busy && exists,
                    )
                    .on_hover_text("Start the app. Windows reads the GPU choice at launch.")
                    .clicked()
                    {
                        launch_at = Some(index);
                    }
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::ARROW_CLOCKWISE),
                        "Restart",
                        btn_w,
                        H_CTRL_SM,
                        !busy && exists,
                    )
                    .on_hover_text(
                        "Close and relaunch the app so the GPU choice takes effect. Asks first.",
                    )
                    .clicked()
                    {
                        restart_at = Some(index);
                    }
                });
            }
            ui.add_space(G3);
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Primary,
                Some(icons::PLUS),
                "Add app...",
                ui.available_width(),
                CONTROL_H,
                !busy,
            )
            .on_hover_text("Pick the app .exe, or drag it onto this window.")
            .clicked()
            {
                add_clicked = true;
            }
            ui.add_space(G2);
            wrapped_note(ui,
                "Choice writes at once and saves itself. Restart the app (tray quit for chat apps) to move it. Smart is Discrete only in Maximum plugged in; pick Discrete to force it. Some apps pick their own GPU and may ignore this.",
                12.5,
                p.faint,
            );
        });
        if add_clicked {
            if let Some(path) = platform::pick_exe_file() {
                self.add_gpu_app(path);
            }
        }
        if let Some(index) = choice_at {
            if let Some(app) = self.cfg.gpu_apps.get(index).cloned() {
                match self.save_settings() {
                    Ok(corrections) => {
                        self.log_corrections(&corrections);
                        let (msg, ok) = self.apply_gpu_app_now(&app);
                        self.gpu_app_status.remove(&app.path);
                        self.toast(msg, ok);
                    }
                    Err(e) => self.toast(format!("Save failed: {e}"), false),
                }
            }
        }
        if let Some(index) = remove_at {
            if index < self.cfg.gpu_apps.len() {
                let removed = self.cfg.gpu_apps.remove(index);
                // Save first: a failed save restores the entry and
                // leaves the Windows preference untouched, instead
                // of a success toast over a removal that returns on
                // next launch with its preference already cleared.
                match self.save_settings() {
                    Ok(corrections) => {
                        self.log_corrections(&corrections);
                        self.gpu_app_icons.remove(&removed.path);
                        self.gpu_app_status.remove(&removed.path);
                        match platform::clear_gpu_app_pref(&removed.path) {
                            Ok(()) => self.toast(
                                format!(
                                    "{} removed and its GPU preference cleared.",
                                    removed.display_name()
                                ),
                                true,
                            ),
                            Err(e) => self.toast(
                                format!("{} removed, but {e}", removed.display_name()),
                                false,
                            ),
                        }
                    }
                    Err(e) => {
                        self.cfg.gpu_apps.insert(index, removed.clone());
                        self.toast(
                            format!(
                                "{} was not removed: save failed: {e}",
                                removed.display_name()
                            ),
                            false,
                        );
                    }
                }
            }
        }
        if let Some(index) = launch_at {
            if let Some(app) = self.cfg.gpu_apps.get(index).cloned() {
                if platform::app_running(std::path::Path::new(&app.path)) {
                    self.toast(
                        format!(
                            "{} is already running, so launching again cannot move its GPU. Use Restart (tray quit for chat apps).",
                            app.display_name()
                        ),
                        false,
                    );
                } else {
                    let (msg, ok) = self.apply_gpu_app_now(&app);
                    if !launch_after_gpu_apply(self.cfg.apply_gpu_preferences, ok) {
                        self.toast(msg, false);
                    } else {
                        self.gpu_app_status.remove(&app.path);
                        match platform::launch_app(
                            std::path::Path::new(&app.path),
                            platform::gpu_app_readback(&app.path),
                        ) {
                            Ok(()) => {
                                self.toast(format!("{} launched. {msg}", app.display_name()), true)
                            }
                            Err(e) => self.toast(e, false),
                        }
                    }
                }
            }
        }
        if let Some(index) = restart_at {
            if let Some(app) = self.cfg.gpu_apps.get(index).cloned() {
                let (msg, ok) = self.apply_gpu_app_now(&app);
                if !launch_after_gpu_apply(self.cfg.apply_gpu_preferences, ok) {
                    self.toast(msg, false);
                } else if platform::app_running(std::path::Path::new(&app.path)) {
                    self.restart_target = Some(app.path);
                    self.modal = Modal::RestartApp;
                } else {
                    self.restart_gpu_app(app.path);
                }
            }
        }
    }

    /// Preset card: five equal buttons filling the card width.
    /// One click fills the numeric values; nothing saves or applies
    /// until the usual Save / Apply, lists and switches stay as they
    /// are, and tweaking a slider afterwards renames the set Custom
    /// (the subtitle says so, no button stays lit).
    fn preset_card(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        // Mutations wait while an update is installing/reopening:
        // the exe is mid-swap and settings saved now would race
        // the relaunched copy.
        let busy = self.busy || self.update_phase.installing();
        let current_preset = SettingsPreset::matching(&self.cfg);
        let mut picked_preset: Option<SettingsPreset> = None;
        theme::card(ui, &p, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            theme::card_title(
                ui,
                &p,
                icons::SQUARES_FOUR,
                "Preset",
                match current_preset {
                    Some(preset) => preset.summary(),
                    None => "Custom values. Pick a preset to start from a known set.",
                },
            );
            ui.add_space(CARD_HEADER_GAP);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                let btn_w = (ui.available_width() - G2 * (SettingsPreset::ALL.len() - 1) as f32)
                    / SettingsPreset::ALL.len() as f32;
                for preset in SettingsPreset::ALL {
                    if theme::button_choice(
                        ui,
                        &p,
                        preset.label(),
                        &format!("Preset: {}", preset.label()),
                        btn_w,
                        CONTROL_H,
                        !busy,
                        current_preset == Some(preset),
                    )
                    .on_hover_text(preset.summary())
                    .clicked()
                    {
                        picked_preset = Some(preset);
                    }
                }
            });
            ui.add_space(G2);
            wrapped_note(
                ui,
                "Sets brightness, refresh, timers, Energy Saver, warning and idle dim only.",
                12.5,
                p.faint,
            );
        });
        if let Some(preset) = picked_preset {
            preset.apply_to(&mut self.cfg);
            self.toast(
                format!(
                    "{} preset filled in. Save settings, then apply a mode.",
                    preset.label()
                ),
                true,
            );
        }
    }

    /// Files card: where the config lives, open it, reload it, or
    /// reset everything. Four equal buttons in a 2x2 grid at column
    /// width; the path wraps whole, never elides.
    fn files_card(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        // Mutations wait while an update is installing/reopening:
        // the exe is mid-swap and settings saved now would race
        // the relaunched copy.
        let busy = self.busy || self.update_phase.installing();
        let mut open_config = false;
        let mut open_folder = false;
        let mut reload = false;
        let mut reset = false;
        theme::card(ui, &p, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            theme::card_title(
                ui,
                &p,
                icons::FOLDER_OPEN,
                "Files",
                if platform::using_fallback_home() {
                    "Plain text config in %LOCALAPPDATA%. Edit by hand any time."
                } else {
                    "Plain text config beside the exe. Edit by hand any time."
                },
            );
            ui.add_space(CARD_HEADER_GAP);
            wrapped_note(
                ui,
                &format!("Config: {}", platform::config_path().display()),
                12.5,
                p.dim,
            );
            ui.add_space(G1);
            wrapped_note(
                ui,
                "Out-of-range values are clamped to safe ranges when loaded.",
                12.5,
                p.faint,
            );
            ui.add_space(G3);
            let btn_w = (ui.available_width() - G2) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::FILE_TEXT),
                    "Open config",
                    btn_w,
                    CONTROL_H,
                    true,
                )
                .clicked()
                {
                    open_config = true;
                }
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::FOLDER_OPEN),
                    "Open folder",
                    btn_w,
                    CONTROL_H,
                    true,
                )
                .clicked()
                {
                    open_folder = true;
                }
            });
            ui.add_space(G2);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::ARROW_CLOCKWISE),
                    "Reload from file",
                    btn_w,
                    CONTROL_H,
                    !busy && !self.update_phase.busy(),
                )
                .clicked()
                {
                    reload = true;
                }
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Danger,
                    Some(icons::ARROW_COUNTER_CLOCKWISE),
                    "Reset to defaults",
                    btn_w,
                    CONTROL_H,
                    !busy && !self.update_phase.busy(),
                )
                .clicked()
                {
                    reset = true;
                }
            });
        });
        if open_config {
            if let Err(e) = platform::open_path(&platform::config_path()) {
                self.toast(e, false);
            }
        }
        if open_folder {
            let dir = platform::config_path()
                .parent()
                .map(|d| d.to_path_buf())
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            if let Err(e) = platform::open_path(&dir) {
                self.toast(e, false);
            }
        }
        if reload {
            if self.settings_dirty() {
                self.modal = Modal::ReloadSettings;
            } else {
                self.reload_settings_from_file();
            }
        }
        if reset {
            self.modal = Modal::Reset;
        }
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        // Mutations wait while an update is installing/reopening:
        // the exe is mid-swap and settings saved now would race
        // the relaunched copy.
        let busy = self.busy || self.update_phase.installing();
        // No repaint request here: the At-a-glance rows are built
        // from cfg when the card renders, after the editing cards
        // in the same frame, so they never lag an edit. Asking for
        // a repaint whenever settings were dirty spun the UI at
        // full frame rate for the whole unsaved session, and the
        // dirty check at the top still missed the first edit.
        let width = ui.available_width();
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.label(theme::rt(
            "Rules for both modes. Apply saves first, so what you see is what runs.",
            F::Reg,
            14.0,
            p.dim,
        ));
        ui.add_space(CARD_GAP);

        let desktop = self
            .hw
            .as_ref()
            .map(|h| !h.machine_kind().is_portable())
            .unwrap_or(false);
        let display_card = |ui: &mut egui::Ui, cfg: &mut Config| {
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::MONITOR,
                    "Display",
                    if desktop {
                        "Desktop: brightness is kept, not applied here."
                    } else {
                        "Brightness per mode and source, plus refresh."
                    },
                );
                ui.add_space(CARD_HEADER_GAP);
                slider_row(
                    ui,
                    &p,
                    "Maximum plugged",
                    "Maximum brightness plugged in.",
                    &mut cfg.maximum_brightness,
                    10..=100,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Maximum battery",
                    "Maximum brightness on battery.",
                    &mut cfg.maximum_brightness_battery,
                    10..=100,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient plugged",
                    "Efficient brightness plugged in.",
                    &mut cfg.efficient_brightness_plugged,
                    10..=100,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient battery",
                    "Efficient brightness on battery.",
                    &mut cfg.efficient_brightness,
                    10..=100,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Maximum refresh",
                    "0 means display maximum, otherwise 24 Hz and up.",
                    &mut cfg.maximum_refresh_hz,
                    0..=480,
                    " Hz",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient refresh",
                    "0 means smart, up to 120 Hz. Lower saves battery.",
                    &mut cfg.efficient_refresh_hz,
                    0..=240,
                    " Hz",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Text size",
                    "Scales all text and controls. 100% is default; larger helps small or high-DPI screens.",
                    &mut cfg.ui_text_scale_percent,
                    90..=150,
                    "%",
                    !busy,
                );
            });
        };
        // 1-23 Hz is never a real panel rate, but it is not snapped
        // per frame: that trapped arrow keys at 0 and 24 (the step
        // into 1 or 23 snapped straight back). The value may rest
        // there while editing; the warning names it and saving
        // corrects it to 0.
        let timers_card = |ui: &mut egui::Ui, cfg: &mut Config| {
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::TIMER,
                    "Timers",
                    "Sleep and screen-off, both modes per source.",
                );
                ui.add_space(CARD_HEADER_GAP);
                slider_row(
                    ui,
                    &p,
                    "Maximum sleep plugged",
                    "Maximum sleep timer plugged in. 0 = never.",
                    &mut cfg.maximum_standby_minutes,
                    0..=240,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Maximum screen plugged",
                    "Maximum screen-off timer plugged in. 0 = stays on.",
                    &mut cfg.maximum_monitor_minutes,
                    0..=120,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Maximum sleep battery",
                    "Maximum sleep timer on battery. Sooner only, never later.",
                    &mut cfg.maximum_standby_battery_minutes,
                    5..=30,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Maximum screen battery",
                    "Maximum screen-off timer on battery. Sooner only, never later.",
                    &mut cfg.maximum_monitor_battery_minutes,
                    1..=10,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient sleep plugged",
                    "Efficient sleep timer plugged in.",
                    &mut cfg.efficient_standby_plugged_minutes,
                    1..=240,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient screen plugged",
                    "Efficient screen-off timer plugged in.",
                    &mut cfg.efficient_monitor_plugged_minutes,
                    1..=120,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient sleep battery",
                    "Efficient sleep timer on battery.",
                    &mut cfg.efficient_standby_minutes,
                    1..=240,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient screen battery",
                    "Efficient screen-off timer on battery.",
                    &mut cfg.efficient_monitor_minutes,
                    1..=120,
                    " min",
                    !busy,
                );
            });
        };
        let battery_card = |ui: &mut egui::Ui, cfg: &mut Config| {
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::BATTERY_HIGH,
                    "Battery",
                    "Energy Saver, warning and idle dim. Battery only.",
                );
                ui.add_space(CARD_HEADER_GAP);
                slider_row(
                    ui,
                    &p,
                    "Efficient Energy Saver",
                    "Efficient Energy Saver from this level. Battery only, never plugged in.",
                    &mut cfg.efficient_energy_saver_percent,
                    10..=50,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Maximum guard",
                    "Maximum Energy Saver guard from this level. Battery only, last-charge guard.",
                    &mut cfg.maximum_energy_saver_percent,
                    10..=30,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Low warning",
                    "Low battery warning at this level. Both modes, earlier only.",
                    &mut cfg.low_battery_warning_percent,
                    10..=30,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient idle dim",
                    "Efficient idle dim to this level. Battery only, before screen off.",
                    &mut cfg.efficient_dimmed_brightness_percent,
                    20..=60,
                    "%",
                    !busy,
                );
            });
        };
        let live_speed = self.live_speed;
        let reduced_motion = self.reduced_motion;
        let browser_card = |ui: &mut egui::Ui, cfg: &mut Config| {
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::GLOBE,
                    "Browser",
                    "Fast plugged in, safe on battery.",
                );
                ui.add_space(CARD_HEADER_GAP);
                switch_row(
                    ui,
                    &p,
                    "pol-browser",
                    "Browser saver policies",
                    "Maximum unthrottled; Efficient sleeps tabs.",
                    "Restart browsers after changing this.",
                    &mut cfg.apply_browser_policies,
                    !busy,
                    reduced_motion,
                );
                segmented_row(
                    ui,
                    &p,
                    "Browser GPU",
                    "Smart: discrete in Maximum plugged in, integrated on battery.",
                    &mut cfg.browser_gpu_preference,
                    ["Smart", "Discrete", "Integrated"],
                    !busy,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-browser-accel",
                    "Hardware acceleration",
                    "On in both modes; software rendering burns CPU.",
                    "Browser hardware acceleration. Turn off only for a driver that breaks with it.",
                    &mut cfg.browser_hardware_acceleration,
                    !busy,
                    reduced_motion,
                );
                segmented_row(
                    ui,
                    &p,
                    "Memory saver",
                    "Efficient memory saver: how soon inactive tabs sleep in Efficient. Maximum keeps tabs awake.",
                    &mut cfg.efficient_memory_saver_level,
                    ["Moderate", "Balanced", "Maximum"],
                    !busy,
                );
            });
        };
        let policies_card = |ui: &mut egui::Ui, cfg: &mut Config| -> Option<LiveUpdateSpeed> {
            let mut picked_speed: Option<LiveUpdateSpeed> = None;
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::SHIELD_CHECK,
                    "Policies",
                    "What else follows the mode.",
                );
                ui.add_space(CARD_HEADER_GAP);
                switch_row(
                    ui,
                    &p,
                    "pol-startup",
                    "Startup apps per mode",
                    "Useful apps stay on, junk stays off, in both modes.",
                    "Startup apps per mode, from the lists below.",
                    &mut cfg.apply_startup_apps,
                    !busy,
                    reduced_motion,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-gpu",
                    "Per-app GPU preferences",
                    "Browsers, chat and pinned apps follow the mode.",
                    "Browsers follow the Browser GPU choice; chat uses integrated in Efficient; pinned apps prefer discrete.",
                    &mut cfg.apply_gpu_preferences,
                    !busy,
                    reduced_motion,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-updates",
                    "Check for updates",
                    "Ask GitHub at startup. Installing needs your click.",
                    "Check only: installing always needs your click in About.",
                    &mut cfg.check_updates,
                    !busy,
                    reduced_motion,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-vendor",
                    "Vendor guidance",
                    "Manual profile and fan steps. Calls no other app.",
                    "Exact manual profile and fan steps for your brand. This app calls no other app.",
                    &mut cfg.show_vendor_guidance,
                    !busy,
                    reduced_motion,
                );
                // Live update speed: a display preference like the
                // theme, so it applies at once and is not part of
                // the Save flow. Same segmented atom as Browser.
                let mut speed_index = LiveUpdateSpeed::ALL
                    .iter()
                    .position(|speed| *speed == live_speed)
                    .unwrap_or(0) as u32;
                segmented_row(
                    ui,
                    &p,
                    "Live update speed",
                    "Dashboard gauges and graph. Applies at once, no Save needed. Low or Paused wakes the machine less.",
                    &mut speed_index,
                    ["Normal", "Low", "Paused"],
                    true,
                );
                if speed_index as usize
                    != LiveUpdateSpeed::ALL
                        .iter()
                        .position(|speed| *speed == live_speed)
                        .unwrap_or(0)
                {
                    picked_speed = LiveUpdateSpeed::ALL.get(speed_index as usize).copied();
                }
            });
            picked_speed
        };
        let glance_card = |ui: &mut egui::Ui, cfg: &Config| {
            let glance = glance_rows(cfg);
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::GAUGE,
                    "At a glance",
                    "Both modes, no truncation.",
                );
                ui.add_space(CARD_HEADER_GAP);
                for (label, value) in &glance {
                    let row_w = ui.available_width();
                    let value_w = (row_w - GLANCE_LABEL_W - GUTTER).max(0.0);
                    let value_font = theme::font_id(F::Reg, 13.0);
                    let value_h = theme::wrapped_height(ui, value, value_font.clone(), value_w);
                    let row_h = (value_h + G2).max(28.0);
                    let (row, _) =
                        ui.allocate_exact_size(egui::vec2(row_w, row_h), egui::Sense::hover());
                    theme::paint_left_centered(
                        ui.painter(),
                        row.left(),
                        row.top() + G1 + 9.0,
                        label,
                        theme::font_id(F::Med, 13.0),
                        p.dim,
                    );
                    theme::paint_wrapped(
                        ui.painter(),
                        egui::Rect::from_min_max(
                            egui::Pos2::new(row.left() + GLANCE_LABEL_W + GUTTER, row.top() + G1),
                            egui::Pos2::new(row.right(), row.bottom()),
                        ),
                        value,
                        value_font,
                        p.text,
                    );
                }
            });
        };
        let mut picked_live_speed: Option<LiveUpdateSpeed> = None;
        // Balanced cards: two equal columns, heights matched by
        // assignment (measured on the demo seed, two GPU apps).
        // Left Preset + Display + Timers + Battery + GPU pinned
        // list + Files; right Browser + Apps on GPU + At a glance
        // + Policies + Startup lists. Every setting stays
        // reachable; only variable-height cards (apps found,
        // warnings, save bar) span the full width below, so neither
        // column can leave a dead stretch beside the other.
        if width >= TWO_COL_MIN_W {
            let col_w = theme::settings_col_width(width);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    ui.set_width(col_w);
                    ui.set_max_width(col_w);
                    self.preset_card(ui);
                    ui.add_space(CARD_GAP);
                    display_card(ui, &mut self.cfg);
                    ui.add_space(CARD_GAP);
                    timers_card(ui, &mut self.cfg);
                    ui.add_space(CARD_GAP);
                    battery_card(ui, &mut self.cfg);
                    ui.add_space(CARD_GAP);
                    theme::card(ui, &p, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        theme::card_title(
                            ui,
                            &p,
                            icons::GRAPHICS_CARD,
                            "GPU pinned apps",
                            "One entry per line. Only entries that already exist are touched.",
                        );
                        ui.add_space(CARD_HEADER_GAP);
                        list_editor(
                            ui,
                            &p,
                            "Discrete-GPU pinned apps",
                            "Exe names, preferring the discrete GPU where one exists.",
                            &mut self.gpu_text,
                            !busy,
                        );
                    });
                    ui.add_space(CARD_GAP);
                    self.files_card(ui);
                });
                ui.add_space(GUTTER);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    ui.set_width(col_w);
                    ui.set_max_width(col_w);
                    browser_card(ui, &mut self.cfg);
                    ui.add_space(CARD_GAP);
                    self.gpu_apps_card(ui);
                    ui.add_space(CARD_GAP);
                    glance_card(ui, &self.cfg);
                    ui.add_space(CARD_GAP);
                    if let Some(speed) = policies_card(ui, &mut self.cfg) {
                        picked_live_speed = Some(speed);
                    }
                    ui.add_space(CARD_GAP);
                    theme::card(ui, &p, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        theme::card_title(
                            ui,
                            &p,
                            icons::LIST_BULLETS,
                            "Startup app lists",
                            "One entry per line. Only entries that already exist are touched.",
                        );
                        ui.add_space(CARD_HEADER_GAP);
                        list_editor(
                            ui,
                            &p,
                            "Useful startup apps",
                            "Stays on in both modes.",
                            &mut self.useful_text,
                            !busy,
                        );
                        list_editor(
                            ui,
                            &p,
                            "Junk startup apps",
                            "Off in both modes.",
                            &mut self.junk_text,
                            !busy,
                        );
                    });
                });
            });
        } else {
            // Narrow: same cards, same row geometry, stacked in
            // reading order. Nothing shrinks or clips.
            self.preset_card(ui);
            ui.add_space(CARD_GAP);
            display_card(ui, &mut self.cfg);
            ui.add_space(CARD_GAP);
            timers_card(ui, &mut self.cfg);
            ui.add_space(CARD_GAP);
            battery_card(ui, &mut self.cfg);
            ui.add_space(CARD_GAP);
            browser_card(ui, &mut self.cfg);
            ui.add_space(CARD_GAP);
            self.gpu_apps_card(ui);
            ui.add_space(CARD_GAP);
            glance_card(ui, &self.cfg);
            ui.add_space(CARD_GAP);
            if let Some(speed) = policies_card(ui, &mut self.cfg) {
                picked_live_speed = Some(speed);
            }
            ui.add_space(CARD_GAP);
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::LIST_BULLETS,
                    "Startup app lists",
                    "One entry per line. Only entries that already exist are touched.",
                );
                ui.add_space(CARD_HEADER_GAP);
                list_editor(
                    ui,
                    &p,
                    "Useful startup apps",
                    "Stays on in both modes.",
                    &mut self.useful_text,
                    !busy,
                );
                list_editor(
                    ui,
                    &p,
                    "Junk startup apps",
                    "Off in both modes.",
                    &mut self.junk_text,
                    !busy,
                );
            });
            ui.add_space(CARD_GAP);
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::GRAPHICS_CARD,
                    "GPU pinned apps",
                    "One entry per line. Only entries that already exist are touched.",
                );
                ui.add_space(CARD_HEADER_GAP);
                list_editor(
                    ui,
                    &p,
                    "Discrete-GPU pinned apps",
                    "Exe names, preferring the discrete GPU where one exists.",
                    &mut self.gpu_text,
                    !busy,
                );
            });
            ui.add_space(CARD_GAP);
            self.files_card(ui);
        }
        if let Some(speed) = picked_live_speed {
            self.set_live_speed(speed);
        }

        if let Some(hw) = &self.hw {
            if !hw.discovered_apps.is_empty() {
                ui.add_space(CARD_GAP);
                theme::card(ui, &p, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    theme::card_title(
                        ui,
                        &p,
                        icons::SQUARES_FOUR,
                        "Apps found on this machine",
                        "Browsers and chat go integrated in Efficient. Launchers stay discrete.",
                    );
                    ui.add_space(CARD_HEADER_GAP);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                        theme::chip_tone(
                            ui,
                            &p,
                            None,
                            &format!("{} apps", hw.discovered_apps.len()),
                            p.accent_text,
                        );
                        for (label, count, _) in app_category_counts(&hw.discovered_apps) {
                            theme::chip_tone(ui, &p, None, &format!("{label} · {count}"), p.text);
                        }
                    });
                    ui.add_space(G2);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                        let app_gpu_mode = match self.current {
                            CurrentMode::Maximum => Some(Mode::Maximum),
                            CurrentMode::Efficient => Some(Mode::Efficient),
                            _ => None,
                        };
                        for app in &hw.discovered_apps {
                            let label = match app_gpu_mode {
                                Some(mode) => {
                                    match discovered_app_gpu_assignment(app, mode, &self.cfg, hw) {
                                        Some(gpu) => format!("{} · {gpu}", app.name),
                                        None => app.name.clone(),
                                    }
                                }
                                None => app.name.clone(),
                            };
                            theme::chip(ui, &p, None, &label);
                        }
                    });
                });
            }
        }

        // Warnings read the lists as typed, not as last saved: an
        // overlap typed a second ago must warn before Save.
        let mut warn_cfg = self.cfg.clone();
        warn_cfg.useful_startup_apps = text_to_list(&self.useful_text);
        warn_cfg.junk_startup_apps = text_to_list(&self.junk_text);
        warn_cfg.high_performance_gpu_apps = text_to_list(&self.gpu_text);
        // Same hardware gate as Diagnostics: without a discrete
        // GPU a discrete pin cannot defeat Efficient, so it does
        // not warn. No scan yet means unknown hardware, so the
        // warnings stay on. has_discrete is part of the cache key:
        // when the scan lands it can flip with the config unchanged,
        // and the cached pre-scan warnings must not survive that.
        let has_discrete = self
            .hw
            .as_ref()
            .map(|h| h.has_discrete_gpu())
            .unwrap_or(true);
        let warnings = match &self.warnings_cache {
            Some((cached_cfg, cached_discrete, cached))
                if *cached_cfg == warn_cfg && *cached_discrete == has_discrete =>
            {
                cached.clone()
            }
            _ => {
                let fresh = warn_cfg.warnings_for_hardware(has_discrete);
                self.warnings_cache = Some((warn_cfg, has_discrete, fresh.clone()));
                fresh
            }
        };
        if !warnings.is_empty() {
            ui.add_space(CARD_GAP);
            theme::card(ui, &p, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                theme::card_title(
                    ui,
                    &p,
                    icons::WARNING,
                    "Check these values",
                    "They still apply. They just look like a mistake.",
                );
                ui.add_space(G2);
                for w in &warnings {
                    // Explicit Wrap: a plain horizontal layout makes
                    // egui labels Extend, so a long warning ran in
                    // one line past the card edge (the release-notes
                    // overflow class). Wrapped lines hang under the
                    // text, beside the icon column.
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        ui.label(theme::icon_rt(icons::WARNING, false, 16.0, p.warning));
                        ui.add_space(G1);
                        ui.add(
                            egui::Label::new(theme::rt(w, F::Med, 13.5, p.warning))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    });
                    ui.add_space(G1);
                }
            });
        }

        if self.settings_dirty() {
            ui.add_space(CARD_GAP);
            let width = ui.available_width();
            // Narrow: label on its own line, buttons under it. One
            // row painted the buttons over the label.
            let stacked = width < 460.0;
            let bar_h = if stacked { 104.0 } else { 64.0 };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, bar_h), egui::Sense::hover());
            theme::raised_surface(
                ui.painter(),
                rect,
                R_CARD,
                &p,
                p.raised,
                p.border_strong,
                3.0,
            );
            let inner = rect.shrink2(egui::vec2(G4, G2));
            let mut bar = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            if stacked {
                // Label line first, then the button row below it,
                // right-aligned on the same inner edge.
                let mut top = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            inner.min,
                            egui::vec2(inner.width(), 32.0),
                        ))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                top.label(theme::icon_rt(icons::PENCIL_SIMPLE, false, 16.0, p.warning));
                top.add_space(G1);
                top.label(theme::rt("Unsaved changes", F::Sb, 14.5, p.text));
                bar = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_max(
                            egui::Pos2::new(inner.left(), inner.top() + 40.0),
                            inner.max,
                        ))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
            } else {
                bar.label(theme::icon_rt(icons::PENCIL_SIMPLE, false, 16.0, p.warning));
                bar.add_space(G1);
                bar.label(theme::rt("Unsaved changes", F::Sb, 14.5, p.text));
            }
            bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::button(
                    ui,
                    &p,
                    BtnKind::Primary,
                    "Save settings (Ctrl+S)",
                    0.0,
                    CONTROL_H,
                    !busy,
                )
                .clicked()
                {
                    self.save_settings_ui();
                }
                ui.add_space(G2);
                if theme::button(ui, &p, BtnKind::Secondary, "Revert", 0.0, CONTROL_H, !busy)
                    .clicked()
                {
                    self.cfg = self.saved_cfg.clone();
                    self.useful_text = list_to_text(&self.cfg.useful_startup_apps);
                    self.junk_text = list_to_text(&self.cfg.junk_startup_apps);
                    self.gpu_text = list_to_text(&self.cfg.high_performance_gpu_apps);
                }
            });
        }
        // Dirty check at the end, after every control ran: the
        // first edit of a session marks diagnostics stale in the
        // same frame it happens. No repaint is requested; the
        // glance already rendered from the edited cfg above.
        if self.settings_dirty() {
            self.diag_dirty = true;
        }
    }
}

/// Wrapped note at exact measured height: text wraps whole inside
/// the card width, never elides, and the card reserves exactly the
/// lines it paints.
fn wrapped_note(ui: &mut egui::Ui, text: &str, size: f32, color: egui::Color32) {
    let width = ui.available_width();
    let font = theme::font_id(F::Reg, size);
    let height = theme::wrapped_height(ui, text, font.clone(), width).max(size + 4.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    theme::paint_wrapped(ui.painter(), rect, text, font, color);
}

/// One settings slider on the atom grid: label in the fixed LABEL_W
/// column, track in the flexible middle, value right-aligned in the
/// fixed VALUE_W column, all dead-centred on one ROW_H line. Help
/// rides the label tooltip, so rows stay one line and no text
/// truncates. Keyboard steps live in theme::slider, unchanged.
#[allow(clippy::too_many_arguments)]
fn slider_row(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    help: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    unit: &str,
    enabled: bool,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_H), egui::Sense::hover());
    let label_rect = egui::Rect::from_min_max(
        rect.min,
        egui::Pos2::new(rect.left() + LABEL_W, rect.bottom()),
    );
    ui.interact(label_rect, ui.id().with(label), egui::Sense::hover())
        .on_hover_text(help);
    theme::paint_elided(
        ui.painter(),
        label_rect,
        label,
        theme::font_id(F::Med, 13.5),
        if enabled { p.text } else { p.faint },
        false,
    );
    let track_w = theme::slider_track_width(width);
    let slider_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.left() + LABEL_W + GUTTER, rect.center().y - 12.0),
        egui::Pos2::new(
            rect.left() + LABEL_W + GUTTER + track_w,
            rect.center().y + 12.0,
        ),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(slider_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    theme::slider(
        &mut child,
        p,
        label,
        value,
        *range.start(),
        *range.end(),
        enabled,
    );
    let text = format!("{value}{unit}");
    theme::paint_elided(
        ui.painter(),
        egui::Rect::from_min_max(
            egui::Pos2::new(rect.right() - VALUE_W, rect.top()),
            rect.max,
        ),
        &text,
        theme::font_id(F::Sb, 15.0),
        if enabled { p.text } else { p.faint },
        true,
    );
}

/// Switch row on the atom grid: title and one short description
/// line left, switch dead-centred vertically with its right edge
/// flush with the card inner edge (the same edge values and
/// segmented buttons end on). A description that wraps at a narrow
/// width grows the row by whole lines; full detail is the tooltip.
#[allow(clippy::too_many_arguments)]
fn switch_row(
    ui: &mut egui::Ui,
    p: &Palette,
    id: &str,
    title: &str,
    desc: &str,
    help: &str,
    on: &mut bool,
    enabled: bool,
    reduced_motion: bool,
) {
    let width = ui.available_width();
    let desc_font = theme::font_id(F::Reg, 12.5);
    let text_w = (width - theme::W_SWITCH - GUTTER).max(120.0);
    let desc_h = theme::wrapped_height(ui, desc, desc_font.clone(), text_w);
    let row_h = (G1 + 20.0 + desc_h + G1).max(SWITCH_ROW_H);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
    let sw_rect = egui::Rect::from_min_size(
        egui::Pos2::new(
            rect.right() - theme::W_SWITCH,
            rect.center().y - theme::H_SWITCH * 0.5,
        ),
        egui::vec2(theme::W_SWITCH, theme::H_SWITCH),
    );
    let mut sw = ui.interact(
        sw_rect,
        ui.id().with(id),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let mut sw_changed = false;
    if enabled && sw.clicked() {
        *on = !*on;
        sw_changed = true;
    }
    theme::scroll_focus_into_view(&sw);
    if sw_changed {
        sw.mark_changed();
    }
    sw.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *on, title));
    let t = switch_position(
        *on,
        ui.ctx().animate_bool(egui::Id::new(id), *on),
        reduced_motion,
    );
    let text_rect = egui::Rect::from_min_max(
        rect.min,
        egui::Pos2::new(rect.right() - theme::W_SWITCH - GUTTER, rect.bottom()),
    );
    ui.interact(
        text_rect,
        ui.id().with(id).with("help"),
        egui::Sense::hover(),
    )
    .on_hover_text(help);
    let painter = ui.painter();
    if sw.hovered() && enabled {
        painter.rect_filled(rect, R_CTRL, p.hover);
    }
    theme::paint_left_centered(
        painter,
        rect.left(),
        rect.top() + G1 + 10.0,
        title,
        theme::font_id(F::Med, 14.5),
        if enabled { p.text } else { p.faint },
    );
    theme::paint_wrapped(
        painter,
        egui::Rect::from_min_max(
            egui::Pos2::new(rect.left(), rect.top() + G1 + 20.0),
            egui::Pos2::new(rect.right() - theme::W_SWITCH - GUTTER, rect.bottom()),
        ),
        desc,
        desc_font,
        p.dim,
    );
    theme::paint_switch(painter, sw_rect, p, t, enabled, sw.has_focus());
    if enabled && sw.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// Segmented choice on the atom grid: label in the fixed LABEL_W
/// column, equal buttons filling the rest of the row at CONTROL_H,
/// dead-centred in ROW_H and ending flush with the card inner
/// right edge. Help rides the label tooltip.
fn segmented_row(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    help: &str,
    value: &mut u32,
    options: [&str; 3],
    enabled: bool,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_H), egui::Sense::hover());
    let label_rect = egui::Rect::from_min_max(
        rect.min,
        egui::Pos2::new(rect.left() + LABEL_W, rect.bottom()),
    );
    ui.interact(label_rect, ui.id().with(label), egui::Sense::hover())
        .on_hover_text(help);
    theme::paint_elided(
        ui.painter(),
        label_rect,
        label,
        theme::font_id(F::Med, 13.5),
        if enabled { p.text } else { p.faint },
        false,
    );
    let btn_w = theme::segmented_btn_width(width, options.len());
    let buttons_rect = egui::Rect::from_min_max(
        egui::Pos2::new(
            rect.left() + LABEL_W + GUTTER,
            rect.center().y - CONTROL_H * 0.5,
        ),
        rect.max,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(buttons_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
    for (i, option) in options.iter().enumerate() {
        if theme::button_choice(
            &mut child,
            p,
            option,
            &format!("{label}: {option}"),
            btn_w,
            CONTROL_H,
            enabled,
            *value == i as u32,
        )
        .clicked()
        {
            *value = i as u32;
        }
    }
}

fn list_editor(
    ui: &mut egui::Ui,
    p: &Palette,
    title: &str,
    desc: &str,
    text: &mut String,
    enabled: bool,
) {
    // Fixed title height and measured description height: editors
    // in one card start their fields on the same line, and a
    // description that wraps grows instead of clipping.
    let width = ui.available_width();
    let (title_rect, _) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::hover());
    theme::paint_left_centered(
        ui.painter(),
        title_rect.left(),
        title_rect.center().y,
        title,
        theme::font_id(F::Med, 14.5),
        p.text,
    );
    ui.add_space(G1);
    let desc_font = theme::font_id(F::Reg, 12.5);
    let desc_h = theme::wrapped_height(ui, desc, desc_font.clone(), width).max(18.0);
    let (desc_rect, _) = ui.allocate_exact_size(egui::vec2(width, desc_h), egui::Sense::hover());
    theme::paint_wrapped(ui.painter(), desc_rect, desc, desc_font, p.dim);
    ui.add_space(G2);
    // Same hand-painted surface as the log filter, so the field
    // follows the app theme instead of the OS-reset egui visuals.
    egui::Frame::none()
        .fill(p.inset)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(R_CTRL)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(160.0)
                .show(ui, |ui| {
                    let field = ui.add_enabled(
                        enabled,
                        egui::TextEdit::multiline(text)
                            .desired_rows(4)
                            .desired_width(ui.available_width())
                            .frame(false)
                            .text_color(p.text)
                            .font(theme::font_id(F::Mono, 12.5))
                            .margin(egui::Margin::same(G2)),
                    );
                    theme::focus_ring(
                        ui.painter(),
                        field.rect.expand(G2),
                        R_CTRL,
                        field.has_focus(),
                        p,
                    );
                    field.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, enabled, title)
                    });
                });
        });
    ui.add_space(G2);
}

// ---------------------------------------------------------------- diagnostics
impl App {
    fn refresh_diag_cache(&mut self) {
        self.rebuild_diag_cache(false);
    }

    /// Rebuild the diagnostic report. Copy/export force a rebuild
    /// so they never hand out a stale report; the config section
    /// carries the list editors' current text and is labelled
    /// unsaved when it differs from the saved settings.
    fn rebuild_diag_cache(&mut self, force: bool) {
        if !force && !self.diag_dirty {
            return;
        }
        let unsaved = self.settings_dirty();
        let mut cfg = self.cfg.clone();
        cfg.useful_startup_apps = text_to_list(&self.useful_text);
        cfg.junk_startup_apps = text_to_list(&self.junk_text);
        cfg.high_performance_gpu_apps = text_to_list(&self.gpu_text);
        let omitted = self.log.first().map(|l| l.seq as usize).unwrap_or(0);
        let fallback;
        let hw = match &self.hw {
            Some(hw) => hw,
            None => {
                fallback = Hardware::default();
                &fallback
            }
        };
        self.diag_cache = diagnostic_full(
            hw,
            &cfg,
            self.last_report.as_ref(),
            self.sensors_ever_polled.then_some(&self.sensors),
            &self.log,
            &platform::now_string(),
            unsaved,
            omitted,
        );
        if force && !cfg.gpu_apps.is_empty() {
            let mut section = String::from("\n## Apps on GPU (proof)\n");
            for app in &cfg.gpu_apps {
                for line in platform::gpu_app_diagnostic_lines(app) {
                    section.push_str(&format!("- {line}\n"));
                }
            }
            // Before the support notes, after the session log.
            match self.diag_cache.find("\n## Notes for support") {
                Some(at) => self.diag_cache.insert_str(at, &section),
                None => self.diag_cache.push_str(&section),
            }
        }
        self.diag_dirty = false;
    }

    fn diagnostics_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        self.refresh_diag_cache();
        // Tiles, problems and buttons scroll as one top region; the
        // report preview keeps a fixed place below. At the 940x620
        // minimum nothing is clipped or pushed off the page.
        let top_h = if self.diag_report_open {
            (ui.available_height() - 168.0).max(180.0)
        } else {
            ui.available_height().max(180.0)
        };
        egui::ScrollArea::vertical()
            .id_salt("diagnostics-top")
            .max_height(top_h)
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - theme::SCROLL_GUTTER).max(0.0));
                // One compact summary strip instead of four big tiles:
                // machine, mode, verify and log counts in a single row.
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                    let machine = self
                        .hw
                        .as_ref()
                        .map(|h| short_machine_name(&h.manufacturer, &h.model))
                        .unwrap_or_else(|| "Scanning".into());
                    theme::chip_tone(ui, &p, Some(icons::DESKTOP_TOWER), &machine, p.text);
                    theme::chip_tone(
                        ui,
                        &p,
                        Some(icons::POWER),
                        &format!(
                            "Mode: {}",
                            current_mode_display(
                                self.current,
                                self.hw
                                    .as_ref()
                                    .map(|h| h.active_plan.as_str())
                                    .unwrap_or(""),
                            )
                        ),
                        p.text,
                    );
                    // Colour by state: not-yet is dim, partial or
                    // drifted warns, rolled back is danger; green
                    // only for a full verify still standing.
                    let (verified, tone) =
                        verified_claim(self.last_report.as_ref(), drift_bad_count(&self.drift));
                    theme::chip_tone(
                        ui,
                        &p,
                        Some(icons::SHIELD_CHECK),
                        &verified,
                        claim_color(&p, tone),
                    );
                    theme::chip_tone(
                        ui,
                        &p,
                        Some(icons::SCROLL),
                        &format!(
                            "Log {} lines \u{b7} {} warn \u{b7} {} err",
                            self.log.len(),
                            self.log
                                .iter()
                                .filter(|l| l.level == LogLevel::Warn)
                                .count(),
                            self.log
                                .iter()
                                .filter(|l| l.level == LogLevel::Error)
                                .count()
                        ),
                        p.dim,
                    );
                });
                ui.add_space(G2);
                // Self-diagnosis: proven problems first, with evidence and the
                // next step. Clean machine = one honest line.
                if self.hw.is_some() {
                    let stale = self
                        .problems_cache
                        .as_ref()
                        .map(|(at, _)| at.elapsed() >= Duration::from_secs(2))
                        .unwrap_or(true);
                    if stale {
                        let problems = match &self.hw {
                            Some(hw_now) => diagnose(
                                hw_now,
                                &self.cfg,
                                self.last_report.as_ref(),
                                self.sensors_ever_polled.then_some(&self.sensors),
                                &self.log,
                            ),
                            None => Vec::new(),
                        };
                        self.problems_cache = Some((Instant::now(), problems));
                    }
                    // Borrowed, never cloned per frame.
                    let problems: &[Problem] = self
                        .problems_cache
                        .as_ref()
                        .map(|(_, problems)| problems.as_slice())
                        .unwrap_or(&[]);
                    let (n_errors, n_warnings, n_info) = problem_counts(problems);
                    let healthy = self.hw.as_ref().map(healthy_checks).unwrap_or_default();
                    let healthy_open = self.diag_healthy_open;
                    let mut toggle_healthy = false;
                    // Bounded: a long problem list scrolls inside its card
                    // instead of pushing the report off the page at 940x620.
                    // Reserve card chrome, the buttons row and a usable
                    // report preview, so nothing is pushed off the page at
                    // the 940x620 minimum size.
                    theme::card(ui, &p, |ui| {
                        theme::card_title(
                            ui,
                            &p,
                            icons::SHIELD_WARNING,
                            "Problems found",
                            "Self-diagnosis over scan, config, sensors and the last apply.",
                        );
                        ui.add_space(G2);
                        // Counts header: the whole diagnosis in one row.
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                            for (text, color) in [
                                (format!("{n_errors} errors"), p.danger),
                                (format!("{n_warnings} warnings"), p.warning),
                                (format!("{n_info} info"), p.dim),
                                (format!("{} checks healthy", healthy.len()), p.success),
                            ] {
                                theme::chip_tone(ui, &p, None, &text, color);
                            }
                        });
                        ui.add_space(G3);
                        if problems.is_empty() {
                            ui.label(theme::rt(
                                "None. Every checked subsystem reported healthy.",
                                F::Reg,
                                13.5,
                                p.success,
                            ));
                        }
                        // Parallel list rows: fixed severity column, then one
                        // text column where finding, evidence and next step all
                        // start on the same line, divider between problems.
                        let last = problems.len().saturating_sub(1);
                        for (i, problem) in problems.iter().enumerate() {
                            let color = match problem.severity {
                                Severity::Error => p.danger,
                                Severity::Warn => p.warning,
                                Severity::Info => p.dim,
                            };
                            let row_w = ui.available_width();
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(G3, 0.0);
                                theme::chip_tone_fixed(
                                    ui,
                                    &p,
                                    problem.severity.label(),
                                    color,
                                    theme::W_SEVERITY_CHIP,
                                );
                                ui.vertical(|ui| {
                                    ui.set_width(theme::problem_text_width(row_w));
                                    ui.spacing_mut().item_spacing = egui::vec2(0.0, G1);
                                    ui.label(theme::rt(
                                        format!("{}: {}", problem.area, problem.finding),
                                        F::Med,
                                        13.0,
                                        p.text,
                                    ));
                                    ui.label(theme::rt(
                                        format!("Evidence: {}", problem.evidence),
                                        F::Reg,
                                        12.0,
                                        p.dim,
                                    ));
                                    ui.label(theme::rt(
                                        format!("Next step: {}", problem.fix),
                                        F::Reg,
                                        12.0,
                                        p.dim,
                                    ));
                                });
                            });
                            if i != last {
                                ui.add_space(G2);
                                ui.separator();
                                ui.add_space(G2);
                            }
                        }
                        if !healthy.is_empty() {
                            ui.add_space(G3);
                            ui.separator();
                            ui.add_space(G2);
                            let label = format!(
                                "{} checks with no problem ({})",
                                if healthy_open { "Hide" } else { "Show" },
                                healthy.len()
                            );
                            if theme::button(
                                ui,
                                &p,
                                BtnKind::Secondary,
                                &label,
                                280.0,
                                H_CTRL_SM,
                                true,
                            )
                            .clicked()
                            {
                                toggle_healthy = true;
                            }
                            if healthy_open {
                                ui.add_space(G2);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                                    for check in &healthy {
                                        theme::chip_tone(
                                            ui,
                                            &p,
                                            Some(icons::CHECK),
                                            check,
                                            p.success,
                                        );
                                    }
                                });
                            }
                        }
                    });
                    if toggle_healthy {
                        self.diag_healthy_open = !self.diag_healthy_open;
                    }
                    ui.add_space(G3);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Primary,
                        Some(icons::COPY),
                        "Copy diagnostic report",
                        0.0,
                        H_CTRL,
                        true,
                    )
                    .clicked()
                    {
                        self.rebuild_diag_cache(true);
                        ui.ctx().copy_text(self.diag_cache.clone());
                        self.toast("Diagnostic report copied.".into(), true);
                    }
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::EXPORT),
                        "Export report",
                        0.0,
                        H_CTRL,
                        true,
                    )
                    .clicked()
                    {
                        self.rebuild_diag_cache(true);
                        let path = platform::data_dir().join(diagnostic_file_name());
                        match platform::write_atomic(&path, &self.diag_cache) {
                            Ok(()) => {
                                self.push_log(
                                    format!("Diagnostic report exported: {}", path.display()),
                                    LogLevel::Ok,
                                );
                                self.toast(format!("Exported to {}", path.display()), true);
                            }
                            Err(e) => self.toast(format!("Export failed: {e}"), false),
                        }
                    }
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::FOLDER_OPEN),
                        "Open folder",
                        0.0,
                        H_CTRL,
                        true,
                    )
                    .clicked()
                    {
                        if let Err(e) = platform::open_path(&platform::data_dir()) {
                            self.toast(e, false);
                        }
                    }
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::SCROLL),
                        if self.diag_report_open {
                            "Hide report preview"
                        } else {
                            "Show report preview"
                        },
                        0.0,
                        H_CTRL,
                        true,
                    )
                    .clicked()
                    {
                        self.diag_report_open = !self.diag_report_open;
                    }
                    // The findings on this page tell the user to re-scan,
                    // so the action belongs here too — same as Scan and
                    // Dashboard — instead of only F5 / Ctrl+R.
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::ARROW_CLOCKWISE),
                        if self.detecting {
                            "Scanning..."
                        } else {
                            "Re-scan (F5)"
                        },
                        0.0,
                        H_CTRL,
                        !self.busy && !self.detecting,
                    )
                    .clicked()
                    {
                        self.go_to_tab(Tab::Scan);
                        self.rescan_async();
                    }
                });
            });
        if !self.diag_report_open {
            return;
        }
        ui.add_space(G3);
        let avail_h = ui.available_height().max(110.0);
        let width = (ui.available_width() - theme::SCROLL_GUTTER).max(0.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, avail_h), egui::Sense::hover());
        theme::inset_surface(ui.painter(), rect, R_CARD, &p, p.inset, p.inset_border);
        let inner = rect.shrink(PAD_INSET);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(ui.clip_rect().intersect(inner));
        // Grouped report preview: section headers stand out, body
        // wraps inside the card, only visible lines are laid out.
        // Row heights are measured with the real fonts at the
        // exact painted width (inner minus the scrollbar gutter)
        // and cached by report hash + width: character-count
        // estimates under-measured word-wrapped lines so rows
        // overlapped, and the full inner width ran text under
        // the scrollbar handle.
        let report_lines: Vec<&str> = self.diag_cache.lines().collect();
        let text_w = theme::diag_text_width(inner.width()).max(80.0);
        let width_key = text_w.round() as i32;
        let cache_key = {
            use std::collections::hash_map::DefaultHasher;
            use std::hash::{Hash, Hasher};
            let mut h = DefaultHasher::new();
            self.diag_cache.hash(&mut h);
            h.finish()
        };
        if self
            .diag_preview_cache
            .as_ref()
            .map(|(k, w, _)| *k != cache_key || *w != width_key)
            .unwrap_or(true)
        {
            let mut offsets = Vec::with_capacity(report_lines.len() + 1);
            offsets.push(0.0f32);
            for line in &report_lines {
                let h = if line.is_empty() {
                    10.0
                } else if let Some(head) = line.strip_prefix("## ") {
                    theme::wrapped_height(&child, head, theme::font_id(F::Sb, 15.0), text_w)
                        .max(20.0)
                        + 10.0
                } else if let Some(head) = line.strip_prefix("### ") {
                    theme::wrapped_height(&child, head, theme::font_id(F::Sb, 13.5), text_w)
                        .max(18.0)
                        + 8.0
                } else if let Some(head) = line.strip_prefix("# ") {
                    theme::wrapped_height(&child, head, theme::font_id(F::Sb, 16.0), text_w)
                        .max(22.0)
                        + 10.0
                } else {
                    theme::wrapped_height(&child, line, theme::font_id(F::Mono, 12.5), text_w)
                        .max(15.0)
                        + 3.0
                };
                offsets.push(offsets.last().unwrap() + h);
            }
            self.diag_preview_cache = Some((cache_key, width_key, offsets));
        }
        let offsets = &self.diag_preview_cache.as_ref().unwrap().2;
        egui::ScrollArea::vertical()
            .id_salt("diagnostic-scroll")
            .show_viewport(&mut child, |ui, viewport| {
                ui.set_width(text_w);
                ui.set_height(*offsets.last().unwrap_or(&0.0));
                let origin = ui.min_rect().min;
                let first = offsets
                    .partition_point(|&y| y < viewport.min.y)
                    .saturating_sub(1);
                let last = offsets
                    .partition_point(|&y| y < viewport.max.y)
                    .min(report_lines.len());
                for idx in first..last {
                    let line = report_lines[idx];
                    if line.is_empty() {
                        continue;
                    }
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(origin.x, origin.y + offsets[idx]),
                        egui::vec2(text_w, offsets[idx + 1] - offsets[idx]),
                    );
                    let mut row = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    if let Some(head) = line.strip_prefix("## ") {
                        row.label(theme::rt(head, F::Sb, 15.0, p.text));
                    } else if let Some(head) = line.strip_prefix("### ") {
                        row.label(theme::rt(head, F::Sb, 13.5, p.accent_text));
                    } else if let Some(head) = line.strip_prefix("# ") {
                        row.label(theme::rt(head, F::Sb, 16.0, p.text));
                    } else {
                        row.add(
                            egui::Label::new(theme::rt(line, F::Mono, 12.5, p.dim))
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                    }
                }
            });
    }
}

// ---------------------------------------------------------------- about
impl App {
    fn about_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let width = ui.available_width();
        // Hero: badge, big name, version, credit buttons. Full width.
        theme::card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                let (badge_rect, _) =
                    ui.allocate_exact_size(egui::vec2(72.0, 72.0), egui::Sense::hover());
                ui.painter().image(
                    self.logo.id(),
                    badge_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                ui.add_space(G4);
                ui.vertical(|ui| {
                    ui.label(theme::rt(APP_NAME, F::Sb, 32.0, p.text));
                    ui.add_space(G1);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                        theme::chip_tone(
                            ui,
                            &p,
                            None,
                            &format!("Version {APP_VERSION}"),
                            p.accent_text,
                        );
                        theme::chip_tone(ui, &p, Some(icons::FAN), &self.fan_label(), p.success);
                        theme::chip_tone(
                            ui,
                            &p,
                            Some(icons::SHIELD_CHECK),
                            "No telemetry",
                            p.success,
                        );
                    });
                    ui.add_space(G2);
                    ui.label(theme::rt(
                        "One switch: Maximum for full speed, Efficient for quiet and battery.",
                        F::Reg,
                        14.5,
                        p.dim,
                    ));
                    ui.add_space(G1);
                    ui.label(theme::rt(
                        "Made by iK4w4 \u{b7} Copyright (c) 2026 iK4w4 \u{b7} PolyForm Noncommercial 1.0.0",
                        F::Reg,
                        12.5,
                        p.faint,
                    ));
                    ui.add_space(G1);
                    ui.label(theme::rt(
                        "Free for personal use with credit. Commercial use needs written permission from iK4w4.",
                        F::Reg,
                        12.5,
                        p.faint,
                    ));
                });
            });
            ui.add_space(G4);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Primary,
                    Some(icons::PAPER_PLANE_TILT),
                    "Telegram @AskKawaBot",
                    0.0,
                    H_CTRL + G1,
                    true,
                )
                .clicked()
                {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab("https://t.me/AskKawaBot"));
                }
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::GITHUB_LOGO),
                    "GitHub iK4w4",
                    0.0,
                    H_CTRL + G1,
                    true,
                )
                .clicked()
                {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab("https://github.com/iK4w4"));
                }
            });
            ui.add_space(G4);
            ui.separator();
            ui.add_space(G3);
            ui.horizontal_top(|ui| {
                let col_w = (ui.available_width() - G2 * 3.0) / 4.0;
                for (value, label) in [
                    ("2", "modes, one switch"),
                    ("Every", "value verified after"),
                    ("0", "telemetry, accounts"),
                    ("OFF", "fan boost, always"),
                ] {
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        ui.label(theme::rt(value, F::Sb, 26.0, p.text));
                        ui.label(theme::rt(label, F::Reg, 12.5, p.dim));
                    });
                }
            });
        });
        ui.add_space(G4);

        // Updates card: notify clearly, notes rendered (never raw
        // markdown), progress in real MB, failure with retry.
        // Nothing installs without the user's click.
        theme::card(ui, &p, |ui| {
            theme::card_title(
                ui,
                &p,
                icons::ARROW_CIRCLE_UP,
                "Updates",
                "From GitHub releases. Nothing installs without your click.",
            );
            ui.add_space(G3);
            let version = self.update_release.as_ref().map(|r| r.version.as_str());
            let (status_color, status_text) = match &self.update_phase {
                UpdatePhase::Failed(_) => (p.danger, self.update_phase.label(version)),
                UpdatePhase::Available => (p.accent_text, self.update_phase.label(version)),
                UpdatePhase::UpToDate => (p.success, self.update_phase.label(version)),
                _ => (p.dim, self.update_phase.label(version)),
            };
            ui.label(theme::rt(status_text, F::Med, 14.0, status_color));
            if self.update_phase.busy() {
                ui.add_space(G3);
                let frac = match self.update_phase {
                    UpdatePhase::Downloading { done, total } if total > 0 => {
                        done as f32 / total as f32
                    }
                    UpdatePhase::Checking => 0.0,
                    _ => 1.0,
                };
                theme::progress_bar(ui, &p, frac, p.accent);
            }
            if self.update_release.is_some() && !self.update_notes.is_empty() {
                ui.add_space(G3);
                // Exact height from measured content: ScrollArea
                // sizing inside the page scroll collapsed the box
                // to a slit. Content width is the card inner width
                // minus box padding and the scrollbar gutter, and
                // bullets wrap at exactly that width.
                let content_w = theme::notes_content_width(ui.available_width());
                let notes_h = self.update_notes_height(ui, content_w, &p) + PAD_INSET * 2.0;
                let (notes_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), notes_h),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(notes_rect, R_CTRL, p.inset);
                ui.painter()
                    .rect_stroke(notes_rect, R_CTRL, Stroke::new(1.0_f32, p.inset_border));
                let mut notes_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(notes_rect.shrink(PAD_INSET))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                // Clip to the box itself: without this the scroll
                // content painted past the box and card edges.
                notes_ui.set_clip_rect(ui.clip_rect().intersect(notes_rect));
                // A new version starts at the top of its notes,
                // never at the previous version's scroll offset
                // with the first line half-cut.
                let notes_version = self
                    .update_release
                    .as_ref()
                    .map(|r| r.version.clone())
                    .unwrap_or_default();
                egui::ScrollArea::vertical()
                    .id_salt(("update-notes", notes_version))
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(&mut notes_ui, |ui| {
                        ui.set_width(content_w);
                        self.release_notes_ui(ui, &p, content_w);
                    });
            }
            ui.add_space(G3);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                let busy = self.update_phase.busy();
                if self.update_release.is_some() {
                    let failed = matches!(self.update_phase, UpdatePhase::Failed(_));
                    let has_asset = self
                        .update_release
                        .as_ref()
                        .map(|r| r.asset.is_some())
                        .unwrap_or(false)
                        || self.update_ready_exe.is_some();
                    let label = if busy {
                        match self.update_phase {
                            UpdatePhase::Downloading { .. } => "Downloading...".to_string(),
                            UpdatePhase::Verifying => "Verifying...".to_string(),
                            UpdatePhase::Restarting => "Reopening...".to_string(),
                            _ => "Working...".to_string(),
                        }
                    } else if !has_asset {
                        "No exe in this release".to_string()
                    } else if failed {
                        "Retry update".to_string()
                    } else {
                        format!(
                            "Update now to {}",
                            self.update_release
                                .as_ref()
                                .map(|r| r.version.clone())
                                .unwrap_or_default()
                        )
                    };
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Primary,
                        Some(icons::DOWNLOAD_SIMPLE),
                        &label,
                        0.0,
                        H_CTRL,
                        !busy && !self.busy && has_asset,
                    )
                    .clicked()
                    {
                        self.install_update();
                    }
                    if !busy
                        && theme::button(ui, &p, BtnKind::Ghost, "Later", 0.0, H_CTRL, true)
                            .clicked()
                    {
                        self.dismiss_update();
                        self.go_to_tab(Tab::Dashboard);
                    }
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::ARROW_SQUARE_OUT),
                        "View release",
                        0.0,
                        H_CTRL,
                        true,
                    )
                    .clicked()
                    {
                        let url = self
                            .update_release
                            .as_ref()
                            .map(|r| r.html_url.clone())
                            .unwrap_or_else(|| update::RELEASES_PAGE.to_string());
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                }
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::ARROWS_CLOCKWISE),
                    if self.update_phase == UpdatePhase::Checking {
                        "Checking..."
                    } else {
                        "Check for updates"
                    },
                    0.0,
                    H_CTRL,
                    !busy,
                )
                .clicked()
                {
                    self.check_updates(true);
                }
            });
        });
        ui.add_space(G4);

        let mode_card = |ui: &mut egui::Ui, glyph: &str, title: &str, sub: &str, lines: &[&str]| {
            theme::card(ui, &p, |ui| {
                theme::card_title(ui, &p, glyph, title, sub);
                ui.add_space(G3);
                check_list(ui, &p, lines, 14.0);
            });
        };
        let max_lines = [
            "Full boost plugged in, bounded on battery",
            "Panel refresh rate, up to its maximum",
            "Every setting applied for a reason",
            "Fans follow temperature, never max",
        ];
        let eff_lines = [
            "Saves where it pays, stays responsive",
            "Lower refresh and brightness",
            "Browser savers on, useful apps kept",
            "Discrete GPU left to sleep where hybrid",
        ];
        if width >= 980.0 {
            ui.horizontal_top(|ui| {
                // Explicit G3 gap only: the default G2 item_spacing
                // also lands on both sides of add_space, which ran
                // this row 8 px past the right edge.
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                let col_w = theme::two_col_width(width);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    mode_card(
                        ui,
                        icons::LIGHTNING,
                        "Maximum",
                        "Plugged in, full speed.",
                        &max_lines,
                    );
                });
                ui.add_space(G3);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    mode_card(
                        ui,
                        icons::LEAF,
                        "Efficient",
                        "Quiet, cool, longer battery.",
                        &eff_lines,
                    );
                });
            });
        } else {
            mode_card(
                ui,
                icons::LIGHTNING,
                "Maximum",
                "Plugged in, full speed.",
                &max_lines,
            );
            ui.add_space(G3);
            mode_card(
                ui,
                icons::LEAF,
                "Efficient",
                "Quiet, cool, longer battery.",
                &eff_lines,
            );
        }
        ui.add_space(G4);

        theme::card(ui, &p, |ui| {
            theme::card_title(
                ui,
                &p,
                icons::SHIELD_CHECK,
                "Safety rules",
                "How every apply is protected.",
            );
            ui.add_space(G3);
            let rules = [
                "Scan first: class, CPU, GPU, RAM, display, battery, apps.",
                "Backup before anything changes. Rollback restores it.",
                "Every value read back and verified after applying.",
                "Fan boost stays OFF. No services or drivers disabled.",
                "GPU load is passive Windows counters only; a sleeping discrete GPU is never woken to read it.",
                (if platform::using_fallback_home() {
                    "Settings are plain text in %LOCALAPPDATA%. No accounts."
                } else {
                    "Settings are plain text beside the exe. No accounts."
                }),
            ];
            if width >= 980.0 {
                ui.horizontal_top(|ui| {
                    // Explicit G3 gap only (see Scan two-column row):
                    // default item_spacing overflowed by 8 px.
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let col_w = theme::two_col_width(ui.available_width());
                    for (i, chunk) in rules.chunks(3).enumerate() {
                        if i > 0 {
                            ui.add_space(G3);
                        }
                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            check_list(ui, &p, chunk, 14.0);
                        });
                    }
                });
            } else {
                check_list(ui, &p, &rules, 14.0);
            }
        });
        ui.add_space(G4);

        // Help card: the few states a user can hit, symptom first,
        // one next step each, in the same aligned list as the rules.
        theme::card(ui, &p, |ui| {
            theme::card_title(
                ui,
                &p,
                icons::QUESTION,
                "If something looks wrong",
                "One symptom, one next step.",
            );
            ui.add_space(G3);
            if width >= 980.0 {
                ui.horizontal_top(|ui| {
                    // Explicit G3 gap only (see Scan two-column row):
                    // default item_spacing overflowed by 8 px.
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let col_w = theme::two_col_width(ui.available_width());
                    for (i, chunk) in HELP_LINES.chunks(3).enumerate() {
                        if i > 0 {
                            ui.add_space(G3);
                        }
                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            check_list(ui, &p, chunk, 14.0);
                        });
                    }
                });
            } else {
                check_list(ui, &p, &HELP_LINES, 14.0);
            }
            ui.add_space(G3);
            // The guide never repeats on its own, but hiding it or
            // finishing the first apply must not make it unreachable:
            // one quiet way back, for this session only.
            if theme::button(
                ui,
                &p,
                BtnKind::Secondary,
                "Show the three-step guide again",
                0.0,
                H_CTRL,
                true,
            )
            .clicked()
            {
                self.guide_reshown = true;
                self.go_to_tab(Tab::Dashboard);
            }
        });
        ui.add_space(G4);
    }
}

/// Native window handle of the root window, or 0 when unavailable.
fn window_handle_of(cc: &eframe::CreationContext<'_>) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

fn main() -> eframe::Result<()> {
    let already_running = platform::already_running();
    if !already_running {
        // A pending update that never reached a first frame after
        // repeated launches rolls back to the previous exe and
        // reopens that instead of opening a broken window.
        if let Ok(exe) = std::env::current_exe() {
            if update::update_launch_attempt(&exe) {
                match update::relaunch_updated(&exe) {
                    Ok(()) => return Ok(()),
                    // The restored exe is this same path: if
                    // spawning it failed, open the window here
                    // instead of exiting silently with no app.
                    Err(e) => eprintln!("AetherMode update: {e}; opening here instead"),
                }
            }
        }
    }
    // Window icon: raw RGBA decoded from the app icon at build-prep time,
    // embedded so no image decoder is needed at runtime.
    let icon = std::sync::Arc::new(egui::IconData {
        rgba: include_bytes!("../assets/icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    });
    // Debug-only render size override for UI proof screenshots.
    #[cfg(debug_assertions)]
    let inner_size = std::env::var("AETHERMODE_DEMO_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])
        })
        .unwrap_or([1440.0, 900.0]);
    #[cfg(not(debug_assertions))]
    let inner_size = [1440.0, 900.0];
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(inner_size)
            .with_min_inner_size([940.0, 620.0])
            .with_title(APP_NAME)
            .with_icon(icon)
            .with_transparent(false),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            let hwnd = platform::init_window(window_handle_of(cc));
            Ok(Box::new(App::new(
                cc.egui_ctx.clone(),
                already_running,
                hwnd,
            )))
        }),
    )
}

#[cfg(test)]
mod nav_tests {
    use super::*;

    #[test]
    fn gpu_status_cache_is_fresh_only_inside_its_ttl() {
        let ttl = Duration::from_secs(2);
        assert!(!cache_fresh(None, ttl));
        assert!(cache_fresh(Some(Duration::from_millis(0)), ttl));
        assert!(cache_fresh(Some(Duration::from_millis(1999)), ttl));
        assert!(!cache_fresh(Some(Duration::from_secs(2)), ttl));
        assert!(!cache_fresh(Some(Duration::from_secs(30)), ttl));
    }

    #[test]
    fn verify_failure_lines_log_error_or_warn_never_info() {
        // Mismatch / unreadable-after-write / registry readback /
        // bare failure: Error. Skipped-but-unreadable: Warn.
        for line in [
            "CPU min: intended AC=5 DC=5, actual AC=5 DC=10",
            "Overlay CPU max: intended AC=99 DC=99, actual AC=100 DC=100",
            "Registry GameDVR: readback does not match the written value",
            "Wi-Fi: unreadable after write",
            "Re-activation after self-correct failed (error 5)",
        ] {
            assert_eq!(verify_log_level(line), LogLevel::Error, "{line}");
        }
        assert_eq!(
            verify_log_level(
                "P-core max: unreadable on a hybrid CPU (expected present); skipped this write"
            ),
            LogLevel::Warn
        );
        assert_eq!(verify_log_level("CPU max: AC=100 DC=100 OK"), LogLevel::Ok);
        assert_eq!(
            verify_log_level("P-core max: absent on this system, skipped"),
            LogLevel::Info
        );
    }

    #[test]
    fn drift_lines_warn_including_the_summary() {
        assert_eq!(
            drift_log_level("Drift: CPU max intended AC=100 DC=100, actual AC=90 DC=90"),
            LogLevel::Warn
        );
        assert_eq!(
            drift_log_level("Drift found: 1 power value(s), 0 registry value(s). Press Apply Maximum to self-correct."),
            LogLevel::Warn
        );
        assert_eq!(drift_log_level("Active plan unreadable."), LogLevel::Warn);
        assert_eq!(
            drift_log_level("No drift: all readable Maximum power values match."),
            LogLevel::Ok
        );
        assert_eq!(
            drift_log_level("Skipped: Idle time check is not present on this system"),
            LogLevel::Info
        );
    }

    #[test]
    fn verified_claim_retires_green_after_drift_or_rollback() {
        let mut r = Report {
            verify_checked: 26,
            verify_ok: 26,
            ..Report::default()
        };
        assert_eq!(
            verified_claim(Some(&r), 0),
            ("Verified 26/26".into(), ClaimTone::Success)
        );
        // Drift since the apply: same counts, no longer green.
        let (text, tone) = verified_claim(Some(&r), 2);
        assert_eq!(tone, ClaimTone::Warning);
        assert!(text.contains("2 drift"), "{text}");
        // Rollback: danger, named.
        r.rolled_back = true;
        let (text, tone) = verified_claim(Some(&r), 0);
        assert_eq!(tone, ClaimTone::Danger);
        assert!(text.contains("rolled back"), "{text}");
        r.rollback_error = Some("plan gone".into());
        assert_eq!(verified_claim(Some(&r), 0).1, ClaimTone::Danger);
        // Partial verify warns; nothing verified yet is dim.
        let partial = Report {
            verify_checked: 26,
            verify_ok: 25,
            ..Report::default()
        };
        assert_eq!(verified_claim(Some(&partial), 0).1, ClaimTone::Warning);
        assert_eq!(
            verified_claim(None, 0),
            ("Not verified yet".into(), ClaimTone::Dim)
        );
        assert_eq!(
            verified_claim(Some(&Report::default()), 0).1,
            ClaimTone::Dim
        );
    }

    #[test]
    fn launch_proceeds_when_gpu_policies_are_off() {
        assert!(launch_after_gpu_apply(false, false));
        assert!(launch_after_gpu_apply(true, true));
        assert!(!launch_after_gpu_apply(true, false));
    }

    #[test]
    fn update_confirms_only_from_the_second_frame() {
        assert!(!update_confirm_due(0, false));
        assert!(update_confirm_due(1, false));
        assert!(update_confirm_due(2, false));
        assert!(!update_confirm_due(1, true));
    }

    // Hybrid-graphics opt-out must stay 0: 1 would ask the driver to
    // render this 2D dashboard on the discrete GPU and keep it awake.
    #[cfg(windows)]
    #[test]
    fn hybrid_graphics_opt_out_stays_integrated() {
        assert_eq!(NvOptimusEnablement, 0);
        assert_eq!(AmdPowerXpressRequestHighPerformance, 0);
    }

    #[test]
    fn release_note_bullets_wrap_inside_the_box() {
        // The 0.3.2 overflow, reproduced as geometry: a real-length
        // bullet at minimum, laptop and wide card widths must wrap
        // to multiple rows, every row inside the exact bullet text
        // width (content minus glyph and gap), never one long line.
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let p = theme::palette(ThemeKind::Dark);
            let notes = "## What's different since 0.3.2\n\n### Fixed\n\n- **Apps on GPU actually applies** \u{2014} adding an app or changing its choice writes the Windows preference at once and saves itself instead of waiting for Save plus a full mode apply, the card shows the preference Windows actually holds, and Smart resolving to system default in Efficient plugged in is named with the Discrete fix instead of looking dead.\n- **Long token** \u{2014} C:\\Users\\Example\\AppData\\Local\\Programs\\SomeVeryLongApplicationName\\SomeVeryLongApplicationName.exe must break inside the box too.\n";
            let blocks = update::parse_notes(notes);
            let bullets: Vec<&Vec<update::NoteSpan>> = blocks
                .iter()
                .filter_map(|b| match b {
                    update::NoteBlock::Bullet(spans) => Some(spans),
                    _ => None,
                })
                .collect();
            assert_eq!(bullets.len(), 2);
            for card_inner in [612.0, 1128.0, 1648.0] {
                let content_w = theme::notes_content_width(card_inner);
                let bullet_w = ctx.fonts(|f| {
                    f.layout_no_wrap(
                        "\u{2022}".to_string(),
                        theme::font_id(F::Reg, 13.0),
                        p.accent_text,
                    )
                    .size()
                    .x
                });
                let text_w = theme::notes_bullet_text_width(content_w, bullet_w);
                assert_eq!(bullet_w + G2 + text_w, content_w);
                for (bi, spans) in bullets.iter().enumerate() {
                    let job = App::note_span_job(spans, 13.0, text_w, &p);
                    let galley = ctx.fonts(|f| f.layout_job(job));
                    // The long bullet wraps at every width; the
                    // long-token bullet wraps at the narrow width
                    // and fits one line when wide, inside the box
                    // either way.
                    if bi == 0 || card_inner < 1000.0 {
                        assert!(
                            galley.rows.len() > 1,
                            "bullet must wrap at card inner {card_inner}"
                        );
                    }
                    assert!(
                        galley.size().x <= text_w + 0.5,
                        "galley {} wider than text width {text_w} at {card_inner}",
                        galley.size().x
                    );
                    for row in &galley.rows {
                        assert!(row.rect.width() <= text_w + 0.5);
                    }
                }
            }
        });
    }

    #[test]
    fn digits_follow_sidebar_order() {
        let titles: Vec<&str> = (1..=6).map(|d| tab_for_digit(d).unwrap().title()).collect();
        assert_eq!(
            titles,
            [
                "Dashboard",
                "Scan",
                "Settings",
                "Live log",
                "Diagnostics",
                "About"
            ]
        );
        assert_eq!(tab_for_digit(0), None);
        assert_eq!(tab_for_digit(7), None);
    }

    #[test]
    fn shortcut_labels_match_digits() {
        for (i, tab) in NAV_TABS.into_iter().enumerate() {
            assert_eq!(tab.shortcut(), format!("Ctrl+{}", i + 1));
            assert_eq!(tab_for_digit(i as u8 + 1), Some(tab));
        }
    }

    #[test]
    fn cycling_wraps_both_ways() {
        assert_eq!(cycled_tab(Tab::Dashboard, true), Tab::Scan);
        assert_eq!(cycled_tab(Tab::About, true), Tab::Dashboard);
        assert_eq!(cycled_tab(Tab::Dashboard, false), Tab::About);
        assert_eq!(cycled_tab(Tab::Settings, false), Tab::Scan);
        let mut tab = Tab::Dashboard;
        for _ in 0..NAV_TABS.len() {
            tab = cycled_tab(tab, true);
        }
        assert_eq!(tab, Tab::Dashboard);
    }

    #[test]
    fn ctrl_s_decision_is_exact() {
        assert_eq!(save_key_action(true, false, false), SaveKeyAction::Save);
        assert_eq!(
            save_key_action(false, false, false),
            SaveKeyAction::AlreadySaved
        );
        // A running job wins over dirty: Apply already saved first.
        assert_eq!(
            save_key_action(true, true, false),
            SaveKeyAction::WaitForJob
        );
        assert_eq!(
            save_key_action(false, true, false),
            SaveKeyAction::WaitForJob
        );
        // A modal wins over everything.
        assert_eq!(save_key_action(true, false, true), SaveKeyAction::Ignore);
        assert_eq!(save_key_action(true, true, true), SaveKeyAction::Ignore);
    }

    #[test]
    fn reopen_update_never_races_a_worker_or_itself() {
        assert!(reopen_update_allowed(
            false,
            false,
            false,
            &UpdatePhase::Failed("x".into())
        ));
        assert!(!reopen_update_allowed(
            true,
            false,
            false,
            &UpdatePhase::Failed("x".into())
        ));
        assert!(!reopen_update_allowed(
            false,
            true,
            false,
            &UpdatePhase::Installing
        ));
        // A background app restart blocks the reopen too: closing
        // mid-restart strands that app closed.
        assert!(!reopen_update_allowed(
            false,
            false,
            true,
            &UpdatePhase::Failed("x".into())
        ));
        assert!(!reopen_update_allowed(
            false,
            false,
            false,
            &UpdatePhase::Restarting
        ));
    }

    #[test]
    fn worker_panic_recovery_only_for_mutating_jobs() {
        // Apply/Rollback may have changed settings: retire the
        // verified claim and re-detect.
        assert!(worker_recovery_redetects(Some(WorkerJob::Apply)));
        assert!(worker_recovery_redetects(Some(WorkerJob::Rollback)));
        // Detect/Drift are read-only: report and stop, no loop,
        // no false "may have changed" claim.
        assert!(!worker_recovery_redetects(Some(WorkerJob::Detect)));
        assert!(!worker_recovery_redetects(Some(WorkerJob::Drift)));
        assert!(WorkerJob::Detect
            .panic_message()
            .contains("Nothing was changed"));
        assert!(WorkerJob::Drift
            .disconnected_message()
            .contains("Nothing was changed"));
        assert!(WorkerJob::Apply.panic_message().contains("partly changed"));
        // Unknown job fails closed as mutating.
        assert!(worker_recovery_redetects(None));
    }

    #[test]
    fn glance_rows_read_live_config() {
        let mut cfg = Config {
            maximum_brightness: 77,
            ..Config::default()
        };
        let rows = glance_rows(&cfg);
        assert_eq!(rows.len(), 5);
        assert!(rows[0].1.starts_with("77% plugged in"), "{}", rows[0].1);
        // An edit is visible in the very next build, same frame.
        cfg.maximum_brightness = 42;
        assert!(glance_rows(&cfg)[0].1.starts_with("42% plugged in"));
    }

    #[test]
    fn sensor_retry_stops_after_repeated_hangs() {
        assert!(sensor_retry_allowed(0));
        assert!(sensor_retry_allowed(4));
        assert!(!sensor_retry_allowed(5));
        assert!(!sensor_retry_allowed(100));
    }

    #[test]
    fn close_decision_never_loses_unsaved_settings() {
        // Clean close passes, dirty close asks, busy asks its own
        // question first, a confirmed close always passes.
        assert_eq!(
            close_action(false, false, false, false, false),
            CloseAction::Allow
        );
        assert_eq!(
            close_action(false, true, false, false, false),
            CloseAction::AskUnsaved
        );
        assert_eq!(
            close_action(true, false, false, false, false),
            CloseAction::AskBusy
        );
        assert_eq!(
            close_action(true, true, false, false, false),
            CloseAction::AskBusy
        );
        assert_eq!(
            close_action(false, true, true, false, false),
            CloseAction::Allow
        );
        assert_eq!(
            close_action(true, true, true, false, false),
            CloseAction::Allow
        );
        // Update downloading asks; installing blocks outright;
        // the confirmed reopen close still passes.
        assert_eq!(
            close_action(false, false, false, true, false),
            CloseAction::AskBusy
        );
        assert_eq!(
            close_action(false, false, false, true, true),
            CloseAction::BlockUpdate
        );
        assert_eq!(sensor_timeout_backoff(1), Duration::from_secs(30));
        assert_eq!(sensor_timeout_backoff(2), Duration::from_secs(60));
        assert_eq!(sensor_timeout_backoff(99), Duration::from_secs(120));
        assert_eq!(
            close_action(false, true, true, true, true),
            CloseAction::Allow
        );
        // Modal Tab trap reaches every button both ways.
        assert_eq!(modal_tab_target(Some(2), 3, false), 0);
        assert_eq!(modal_tab_target(Some(0), 3, false), 1);
        assert_eq!(modal_tab_target(Some(1), 3, false), 2);
        assert_eq!(modal_tab_target(Some(2), 3, true), 1);
        assert_eq!(modal_tab_target(Some(0), 3, true), 2);
        assert_eq!(modal_tab_target(Some(0), 2, false), 1);
        assert_eq!(modal_tab_target(Some(1), 2, true), 0);
        assert_eq!(modal_tab_target(Some(0), 1, false), 0);
        assert_eq!(modal_tab_target(None, 3, false), 0);
        assert_eq!(modal_tab_target(None, 3, true), 2);
        // Save / Don't save / Cancel fill the dialog exactly.
        assert_eq!(
            CLOSE_UNSAVED_BUTTONS.iter().sum::<f32>() + G2 * 2.0,
            440.0 - G5 * 2.0
        );
        assert!(CLOSE_UNSAVED_BUTTONS.iter().all(|w| *w >= 120.0));
    }

    #[test]
    fn f1_help_list_is_complete_and_exact() {
        assert!(help_key_opens(false, false, false, false));
        // Plain F1 only, never behind a modal.
        assert!(!help_key_opens(true, false, false, false));
        assert!(!help_key_opens(false, true, false, false));
        assert!(!help_key_opens(false, false, true, false));
        assert!(!help_key_opens(false, false, false, true));
        let rows = shortcut_help_rows();
        // Every page key is listed with its real page, in sidebar order.
        for (i, tab) in NAV_TABS.into_iter().enumerate() {
            assert_eq!(rows[i + 1].0, tab.shortcut());
            assert_eq!(rows[i + 1].1, format!("Go to {}", tab.title()));
        }
        let keys: Vec<&str> = rows.iter().map(|(k, _)| *k).collect();
        for key in [
            "F1",
            "Ctrl+Tab",
            "Ctrl+Shift+Tab",
            "Ctrl+S",
            "Ctrl+F",
            "F5 / Ctrl+R",
            "Esc",
        ] {
            assert!(keys.contains(&key), "help list misses {key}");
        }
        // No key is listed twice, no row is blank.
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len());
        assert!(rows.iter().all(|(k, a)| !k.is_empty() && !a.is_empty()));
    }

    #[test]
    fn help_lines_cover_the_real_states_and_stay_scannable() {
        // Every state a user can hit has its next step named, with
        // the real control or page it lives on.
        let joined = HELP_LINES.join("\n");
        for needle in [
            "Relaunch as administrator",
            "Check drift",
            "Roll back",
            "unknown is never guessed",
            "old exe is restored",
            "@AskKawaBot",
            "removing anything personal",
        ] {
            assert!(joined.contains(needle), "help misses {needle}");
        }
        // Symptom first on every line, short enough to scan, no
        // line repeated and none blank.
        for line in HELP_LINES {
            assert!(line.contains(": "), "no symptom first: {line}");
            assert!(line.chars().count() <= 140, "too long to scan: {line}");
        }
        let mut sorted = HELP_LINES.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), HELP_LINES.len());
    }

    #[test]
    fn ctrl_f_and_esc_decisions_are_exact() {
        // Plain Ctrl+F finds; Shift or Alt with it, or a modal, does not.
        assert!(find_key_opens(false, false, false));
        assert!(!find_key_opens(true, false, false));
        assert!(!find_key_opens(false, true, false));
        assert!(!find_key_opens(false, false, true));
        // Esc clears only a non-empty log filter on the Live log page.
        assert!(esc_clears_log_filter(Tab::Log, false, false));
        assert!(!esc_clears_log_filter(Tab::Log, true, false));
        assert!(!esc_clears_log_filter(Tab::Log, false, true));
        for tab in NAV_TABS {
            if tab != Tab::Log {
                assert!(!esc_clears_log_filter(tab, false, false));
            }
        }
    }

    #[test]
    fn refresh_key_decision_is_exact() {
        // Idle refreshes; a running scan or job answers instead of
        // starting a second scan, and a modal wins over everything.
        assert_eq!(
            refresh_key_action(false, false, false),
            RefreshKeyAction::Rescan
        );
        assert_eq!(
            refresh_key_action(false, true, false),
            RefreshKeyAction::AlreadyScanning
        );
        assert_eq!(
            refresh_key_action(true, false, false),
            RefreshKeyAction::WaitForJob
        );
        assert_eq!(
            refresh_key_action(true, true, false),
            RefreshKeyAction::WaitForJob
        );
        assert_eq!(
            refresh_key_action(false, false, true),
            RefreshKeyAction::Ignore
        );
        assert_eq!(
            refresh_key_action(true, true, true),
            RefreshKeyAction::Ignore
        );
    }

    #[test]
    fn first_apply_guide_shows_until_done_and_fills_its_row() {
        // Shows while nothing was applied and it was never hidden,
        // so quitting before the first apply resumes it next launch.
        assert!(guide_visible(false, None, false));
        // Hiding it, or any applied mode, ends it on its own: existing
        // installs that already applied a mode never see it unasked.
        assert!(!guide_visible(true, None, false));
        assert!(!guide_visible(false, Some("Maximum"), false));
        assert!(!guide_visible(true, Some("Efficient"), false));
        // Asking for it again from About always brings it back for
        // the session, hidden or long finished alike.
        assert!(guide_visible(true, None, true));
        assert!(guide_visible(true, Some("Maximum"), true));
        // Scan is step one, Dashboard carries steps two and three:
        // step two until a mode card is picked, step three after —
        // the target defaults to Maximum, so only a real click
        // counts as picking. Other pages carry no guide.
        assert_eq!(guide_current_step(Tab::Scan, false), Some(0));
        assert_eq!(guide_current_step(Tab::Scan, true), Some(0));
        assert_eq!(guide_current_step(Tab::Dashboard, false), Some(1));
        assert_eq!(guide_current_step(Tab::Dashboard, true), Some(2));
        for tab in [Tab::Settings, Tab::Log, Tab::Diagnostics, Tab::About] {
            assert_eq!(guide_current_step(tab, false), None);
            assert_eq!(guide_current_step(tab, true), None);
        }
        assert_eq!(GUIDE_STEPS.len(), 3);
        assert!(GUIDE_STEPS.iter().all(|s| !s.is_empty()));
        // Three equal cells and their two gaps fill the row exactly,
        // from the narrowest content width to a wide window.
        for row_w in [640.0_f32, 900.0, 1200.0] {
            assert_eq!(guide_step_width(row_w) * 3.0 + G2 * 2.0, row_w);
        }
        assert_eq!(guide_step_width(0.0), 0.0);
    }

    #[test]
    fn text_list_matches_agrees_with_text_to_list() {
        // The allocation-free unsaved check must answer exactly what
        // building the list answered, whitespace and blank lines
        // included, in both directions.
        let cases: &[(&str, &[&str])] = &[
            ("", &[]),
            ("  \n\n", &[]),
            ("a.exe", &["a.exe"]),
            (" a.exe \n b.exe ", &["a.exe", "b.exe"]),
            ("a.exe\n\nb.exe\n", &["a.exe", "b.exe"]),
            ("a.exe\r\nb.exe", &["a.exe", "b.exe"]),
            ("a.exe", &["a.exe", "b.exe"]),
            ("a.exe\nb.exe", &["a.exe"]),
            ("b.exe\na.exe", &["a.exe", "b.exe"]),
            ("A.exe", &["a.exe"]),
        ];
        for (text, saved) in cases {
            let saved: Vec<String> = saved.iter().map(|s| s.to_string()).collect();
            assert_eq!(
                text_list_matches(text, &saved),
                text_to_list(text) == saved,
                "text={text:?} saved={saved:?}"
            );
        }
    }

    #[test]
    fn manual_update_check_that_dies_reports_instead_of_going_quiet() {
        // A check thread that died without answering: the sender is
        // dropped, so the channel reads Disconnected.
        let ctx = egui::Context::default();
        let mut app = App::new(ctx.clone(), true, 0);
        let (tx, rx) = channel::<Result<update::Release, String>>();
        drop(tx);
        app.update_rx = Some(rx);
        app.update_manual = true;
        app.update_phase = UpdatePhase::Checking;
        app.poll_update(&ctx);
        assert!(app.update_rx.is_none());
        match &app.update_phase {
            UpdatePhase::Failed(e) => {
                assert!(e.contains("stopped unexpectedly"), "{e}");
            }
            other => panic!("a manual check that died must report Failed, got {other:?}"),
        }
        assert!(
            app.toast
                .as_ref()
                .map(|t| t.text.contains("stopped unexpectedly"))
                .unwrap_or(false),
            "a manual check that died must toast its failure"
        );
        // The startup check stays quiet by design.
        let (tx, rx) = channel::<Result<update::Release, String>>();
        drop(tx);
        app.update_rx = Some(rx);
        app.update_manual = false;
        app.update_phase = UpdatePhase::Checking;
        app.poll_update(&ctx);
        assert_eq!(app.update_phase, UpdatePhase::Idle);
    }
}
