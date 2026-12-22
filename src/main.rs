//! Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.
//!
//! AetherMode: one-switch Maximum / Efficient power modes for any machine.
//! 100% pure Rust, native egui UI, no web, no scripts, no telemetry.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod core;
mod platform;
mod theme;
mod update;

use core::*;
use egui::Stroke;
use egui_phosphor::regular as icons;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};
use theme::{
    BtnKind, Palette, ThemeKind, F, G1, G2, G3, G4, G5, G6, H_CHIP, H_CTRL, H_CTRL_SM,
    H_GAUGE_CARD, H_GRAPH_CARD, H_HEADER, H_HERO, H_STATUS, PAD_CARD, PAD_INSET, R_CARD, R_CTRL,
    SIDEBAR_W,
};

#[derive(Clone, Copy, PartialEq, Eq)]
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modal {
    None,
    Rollback,
    Reset,
    MaxOnBattery,
    CloseBusy,
    ReloadSettings,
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

/// (log length, filter text, level filter, row indices, level counts)
type LogRowsCache = (usize, String, Option<LogLevel>, Vec<usize>, [usize; 4]);

struct App {
    ctx: egui::Context,
    hw: Option<Hardware>,
    detecting: bool,
    first_detect_done: bool,
    /// True on the very first launch (no config file existed yet): the scan
    /// view opens as soon as the first detection lands.
    first_run: bool,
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
    pal: Palette,
    /// True when the window really blends with the desktop (alpha backdrop).
    glass: bool,
    /// Native window handle, for title-bar theming. 0 when unavailable.
    hwnd: isize,
    state: platform::AppState,
    modal: Modal,
    toast: Option<Toast>,
    log_filter: String,
    log_level_filter: Option<LogLevel>,
    log_follow: bool,
    diag_cache: String,
    diag_dirty: bool,
    /// Cached self-diagnosis (recomputed at most every 2 s or when the
    /// diagnostic inputs change; never per animation frame).
    problems_cache: Option<(Instant, Vec<Problem>)>,
    /// Cached log filter rows + level counts, keyed by log length,
    /// filter text and level filter.
    log_rows_cache: Option<LogRowsCache>,
    already_running: bool,
    close_confirmed: bool,
    useful_text: String,
    junk_text: String,
    gpu_text: String,
    rx: Option<Receiver<Msg>>,
    /// Latest live sensor snapshot (real values only, fields may be empty).
    sensors: Sensors,
    sensor_rx: Option<Receiver<Sensors>>,
    sensor_inflight: bool,
    sensor_started: Option<Instant>,
    last_sensor_poll: Option<Instant>,
    /// When the vendor status source last answered. Older readings are
    /// labelled stale instead of being presented as live.
    /// Modal that already received its initial focus.
    modal_focused: Option<Modal>,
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
    /// Cached backup existence (filesystem check at most every 2 s,
    /// never per animation frame).
    has_backup_cache: Option<(Instant, bool)>,
    verify_expanded: bool,
    /// Debug demo seed active: sensor polling must not overwrite it.
    /// Only the debug-only seed sets this; release builds never do.
    demo_seed: bool,
    update_status: String,
    update_release: Option<update::Release>,
    update_rx: Option<Receiver<Result<update::Release, String>>>,
    update_manual: bool,
    update_installing: bool,
    update_install_rx: Option<Receiver<Result<(), String>>>,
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

impl App {
    fn new(ctx: egui::Context, already_running: bool, glass: bool, hwnd: isize) -> Self {
        let state = platform::load_state();
        let theme_kind = ThemeKind::from_label(&state.theme);
        let pal = theme::palette(theme_kind, glass);
        theme::apply_visuals(&ctx, &pal);
        let first_run = !state.scan_seen && !already_running;
        let logo = ctx.load_texture(
            "aethermode-logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [128, 128],
                include_bytes!("../assets/icon-128.rgba"),
            ),
            egui::TextureOptions::LINEAR,
        );
        let (cfg, notes) = platform::load_config();
        let mut app = App {
            ctx,
            hw: None,
            detecting: false,
            first_detect_done: false,
            first_run,
            current: CurrentMode::Unknown,
            saved_cfg: cfg.clone(),
            useful_text: list_to_text(&cfg.useful_startup_apps),
            junk_text: list_to_text(&cfg.junk_startup_apps),
            gpu_text: list_to_text(&cfg.high_performance_gpu_apps),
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
            pal,
            glass,
            hwnd,
            state,
            modal: Modal::None,
            toast: None,
            log_filter: String::new(),
            log_level_filter: None,
            log_follow: true,
            diag_cache: String::new(),
            diag_dirty: true,
            problems_cache: None,
            log_rows_cache: None,
            already_running,
            close_confirmed: false,
            rx: None,
            sensors: Sensors::default(),
            sensor_rx: None,
            sensor_inflight: false,
            sensor_started: None,
            last_sensor_poll: None,
            modal_focused: None,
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
            has_backup_cache: None,
            verify_expanded: false,
            demo_seed: false,
            update_status: String::new(),
            update_release: None,
            update_rx: None,
            update_manual: false,
            update_installing: false,
            update_install_rx: None,
            logo,
            #[cfg(debug_assertions)]
            frame_count: 0,
            #[cfg(debug_assertions)]
            sample_count: 0,
        };
        update::cleanup_old_exe();
        app.push_log(format!("{APP_NAME} {APP_VERSION} started."), LogLevel::Info);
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
        if !glass {
            app.push_log(
                "Window backdrop unavailable: using opaque surfaces.".into(),
                LogLevel::Info,
            );
        }
        for note in notes {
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
            self.theme_kind = ThemeKind::from_label(&theme);
            self.pal = theme::palette(self.theme_kind, self.glass);
            theme::apply_visuals(&self.ctx, &self.pal);
        }
        self.first_detect_done = true;
        self.current = CurrentMode::Maximum;
        self.target = Mode::Maximum;
        if desktop {
            // Example desktop: single display GPU, no battery, no vendor
            // sensor. The GPU reads Active with load, never Asleep.
            self.hw = Some(Hardware {
                manufacturer: "Example Systems".into(),
                model: "Desktop X1".into(),
                cpu: "Intel(R) Core(TM) i7-12700".into(),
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
                storage_model: "Example NVMe SSD".into(),
                storage_capacity_gb: Some(1000),
                storage_bus: "NVMe".into(),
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
                gpu_load_percent: Some(6.0),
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
                os_edition: "Windows 11 Home".into(),
                bios_version: "1.10".into(),
                bios_date: "01/01/2026".into(),
                active_plan: "AetherMode Maximum".into(),
                storage_model: "Example NVMe SSD".into(),
                storage_capacity_gb: Some(1000),
                storage_bus: "NVMe".into(),
                battery_percent: Some(80),
                on_ac: Some(true),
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
                cpu_load_percent: Some(18.0),
                ram_used_percent: Some(44.0),
                ram_used_gb: Some(14.1),
                ram_total_gb: Some(32.0),
                ..Default::default()
            };
            for i in 0..120 {
                let t = i as f64 * 0.5;
                self.cpu_load_samples
                    .push(t, 18.0 + (i as f32 * 0.07).sin() * 6.0);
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
        self.push_log("Demo seed (debug build only).".into(), LogLevel::Info);
        self.push_log(
            "Scan finished: machine class and hardware read.".into(),
            LogLevel::Ok,
        );
        self.push_log(
            "Maximum applied and verified. Failed steps: 0.".into(),
            LogLevel::Ok,
        );
        self.push_log(
            "Vendor profile is a manual step on this machine.".into(),
            LogLevel::Warn,
        );
        self.push_log(
            "Live sensors sampling twice a second.".into(),
            LogLevel::Info,
        );
    }

    fn push_log(&mut self, text: String, level: LogLevel) {
        self.log.push(LogLine::new(text, level));
        if self.log.len() > 2000 {
            let excess = self.log.len() - 2000;
            self.log.drain(..excess);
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
    fn spawn<F>(&mut self, job: F)
    where
        F: FnOnce(Sender<Msg>, egui::Context) + Send + 'static,
    {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let tx_panic = tx.clone();
            let ctx_panic = ctx.clone();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(tx, ctx)));
            if result.is_err() {
                let _ = tx_panic.send(Msg::Panicked(
                    "A background task stopped unexpectedly. Nothing else was changed by that task."
                        .into(),
                ));
                ctx_panic.request_repaint();
            }
        });
    }

    fn detect_async(&mut self) {
        if self.detecting || self.busy {
            return;
        }
        self.detecting = true;
        let cfg = self.cfg.clone();
        self.spawn(move |tx, ctx| {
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
                    let sensors = &self.sensors;
                    // Keep the header/dashboard battery facts fresh too.
                    if let Some(hw) = &mut self.hw {
                        if sensors.battery_percent.is_some() {
                            hw.battery_percent = sensors.battery_percent;
                        }
                        if sensors.on_ac.is_some() {
                            hw.on_ac = sensors.on_ac;
                        }
                        hw.discharge_watts = sensors.discharge_watts;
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
                        self.push_log(
                            "Sensor poll timed out and was restarted.".into(),
                            LogLevel::Warn,
                        );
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
        let cadence = sensor_cadence();
        let age = self.last_sensor_poll.map(|t| t.elapsed());
        if poll_due(age, cadence, self.sensor_inflight) {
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
        let frame = if focused {
            graph_frame_interval()
        } else {
            graph_frame_interval_unfocused()
        };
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
        self.cfg.maximum_brightness != self.saved_cfg.maximum_brightness
            || self.cfg.efficient_brightness != self.saved_cfg.efficient_brightness
            || self.cfg.maximum_refresh_hz != self.saved_cfg.maximum_refresh_hz
            || self.cfg.efficient_refresh_hz != self.saved_cfg.efficient_refresh_hz
            || self.cfg.efficient_standby_minutes != self.saved_cfg.efficient_standby_minutes
            || self.cfg.efficient_monitor_minutes != self.saved_cfg.efficient_monitor_minutes
            || self.cfg.apply_browser_policies != self.saved_cfg.apply_browser_policies
            || self.cfg.apply_startup_apps != self.saved_cfg.apply_startup_apps
            || self.cfg.apply_gpu_preferences != self.saved_cfg.apply_gpu_preferences
            || self.cfg.show_vendor_guidance != self.saved_cfg.show_vendor_guidance
            || text_to_list(&self.useful_text) != self.saved_cfg.useful_startup_apps
            || text_to_list(&self.junk_text) != self.saved_cfg.junk_startup_apps
            || text_to_list(&self.gpu_text) != self.saved_cfg.high_performance_gpu_apps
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

    fn apply(&mut self, mode: Mode) {
        if self.busy || self.detecting {
            return;
        }
        // Apply always saves the current settings first, so what is on
        // screen is what gets applied.
        match self.save_settings() {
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
        self.spawn(move |tx, ctx| {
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
        if self.busy || self.detecting {
            return;
        }
        // Same rules as Apply: save first, so drift never reports
        // against stale or unsaved settings.
        match self.save_settings() {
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
        self.progress_label = format!("Checking {} drift...", self.target.label());
        let cfg = self.cfg.clone();
        let mode = self.target;
        self.spawn(move |tx, ctx| {
            let lines = platform::drift_check(mode, &cfg);
            let _ = tx.send(Msg::Drift(lines));
            ctx.request_repaint();
        });
    }

    fn rollback_async(&mut self) {
        if self.busy || self.detecting {
            return;
        }
        self.busy = true;
        self.busy_since = Some(Instant::now());
        self.busy_job = "Rollback";
        self.busy_warned = false;
        self.progress_label = "Rolling back...".into();
        self.push_log("--- Roll back ---".into(), LogLevel::Info);
        self.spawn(move |tx, ctx| {
            let result = platform::rollback_last();
            let _ = tx.send(Msg::RolledBack(result));
            ctx.request_repaint();
        });
    }

    fn check_updates(&mut self, manual: bool) {
        if self.update_rx.is_some() || self.update_installing {
            return;
        }
        self.update_manual = manual;
        if manual {
            self.update_status = "Checking GitHub...".into();
        }
        let (tx, rx) = channel();
        self.update_rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check_latest());
            ctx.request_repaint();
        });
    }

    fn poll_update(&mut self) {
        if let Some(rx) = &self.update_install_rx {
            if let Ok(Err(e)) = rx.try_recv() {
                self.update_install_rx = None;
                self.update_installing = false;
                self.update_status = format!("Update failed: {e}. Nothing was changed.");
                self.push_log(
                    format!("Update failed: {e}. Nothing was changed."),
                    LogLevel::Error,
                );
                self.toast("Update failed. Nothing was changed.".into(), false);
            }
        }
        let Some(rx) = &self.update_rx else { return };
        match rx.try_recv() {
            Ok(Ok(release)) => {
                self.update_rx = None;
                if update::is_newer(&release.version, APP_VERSION) {
                    self.update_status = format!("Version {} is available.", release.version);
                    self.push_log(
                        format!(
                            "Update available: {} (you have {}). Open About to install.",
                            release.version, APP_VERSION
                        ),
                        LogLevel::Info,
                    );
                    self.toast(format!("Update {} available.", release.version), true);
                    self.update_release = Some(release);
                } else {
                    self.update_status = format!("You are on the latest version ({APP_VERSION}).");
                    self.update_release = None;
                    if self.update_manual {
                        self.toast("Already on the latest version.".into(), true);
                    }
                }
            }
            Ok(Err(e)) => {
                self.update_rx = None;
                // Startup check fails quietly (offline, no release yet):
                // a log note only, never a Problem. Manual check reports.
                self.update_status = format!("Update check: {e}.");
                self.push_log(format!("Update check: {e}."), LogLevel::Info);
                if self.update_manual {
                    self.toast(format!("Update check failed: {e}"), false);
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.update_rx = None;
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn install_update(&mut self) {
        let Some(release) = self.update_release.clone() else {
            return;
        };
        if self.update_installing || self.busy {
            return;
        }
        self.update_installing = true;
        self.update_status = format!("Downloading {}...", release.version);
        let (tx, rx) = channel();
        self.update_install_rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || match update::download_and_install(&release) {
            Ok(exe) => {
                let _ = std::process::Command::new(&exe).spawn();
                std::process::exit(0);
            }
            Err(e) => {
                let _ = tx.send(Err(e));
                ctx.request_repaint();
            }
        });
        self.push_log(
            "Update download started. The app restarts when it is installed.".into(),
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
                    if label != self.last_logged_progress {
                        self.push_log(
                            format!("[{:>3.0}%] {label}", self.progress * 100.0),
                            LogLevel::Info,
                        );
                        self.last_logged_progress = label.clone();
                    }
                    self.progress_label = label;
                }
                Ok(Msg::Done(report)) => {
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
                    self.push_log(report.headline(), level);
                    for s in &report.steps {
                        self.push_log(
                            format!(
                                "[{}] {} - {}",
                                if s.ok { "OK" } else { "FAILED" },
                                s.name,
                                s.detail
                            ),
                            if s.ok {
                                LogLevel::Info
                            } else {
                                LogLevel::Error
                            },
                        );
                    }
                    for v in &report.verify {
                        self.push_log(format!("verify: {v}"), LogLevel::Info);
                    }
                    for m in &report.manual {
                        // Guidance, not a warning: a perfect apply must
                        // read 0 warnings, matching Problems found.
                        self.push_log(format!("manual: {m}"), LogLevel::Info);
                    }
                    let ok = report.fully_verified() && !report.aborted_before_changes();
                    if ok {
                        self.state.last_mode = Some(report.mode.clone());
                        self.state.last_apply_time = report.finished_at.clone();
                        self.state.verify_ok = true;
                        platform::save_state(&self.state);
                    }
                    self.toast(report.headline(), ok);
                    self.verify_expanded = false;
                    self.last_report = Some(*report);
                    self.diag_dirty = true;
                    // Re-detect on a fresh channel. The old receiver is
                    // finished; keeping it would report a phantom crash.
                    self.rx = None;
                    self.detect_async();
                    spawned_new = self.rx.is_some();
                    break;
                }
                Ok(Msg::Detected(hw, current)) => {
                    self.detecting = false;
                    self.current = current;
                    if !self.first_detect_done {
                        self.first_detect_done = true;
                        for line in hw.summary_lines() {
                            self.push_log(line, LogLevel::Info);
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
                            format!("Hardware re-detected. Current mode: {}.", current.label()),
                            LogLevel::Info,
                        );
                    }
                    self.sensors.battery_percent = hw.battery_percent;
                    self.sensors.on_ac = hw.on_ac;
                    self.sensors.discharge_watts = hw.discharge_watts;
                    self.last_sensor_poll = None;
                    self.hw = Some(*hw);
                    self.diag_dirty = true;
                }
                Ok(Msg::Drift(lines)) => {
                    self.busy = false;
                    self.busy_since = None;
                    for line in &lines {
                        let level = if line.starts_with("Drift:") {
                            LogLevel::Warn
                        } else {
                            LogLevel::Info
                        };
                        self.push_log(line.clone(), level);
                    }
                    self.drift = lines;
                }
                Ok(Msg::RolledBack(result)) => {
                    self.busy = false;
                    self.busy_since = None;
                    match result {
                        Ok(msg) => {
                            self.push_log(msg.clone(), LogLevel::Ok);
                            self.toast("Rollback complete.".into(), true);
                            self.state.last_mode = None;
                            self.state.last_apply_time.clear();
                            platform::save_state(&self.state);
                        }
                        Err(e) => {
                            self.push_log(e.clone(), LogLevel::Error);
                            self.toast(e, false);
                        }
                    }
                    self.diag_dirty = true;
                    self.rx = None;
                    self.detect_async();
                    spawned_new = self.rx.is_some();
                    break;
                }
                Ok(Msg::Panicked(msg)) => {
                    self.busy = false;
                    self.busy_since = None;
                    self.detecting = false;
                    self.push_log(msg.clone(), LogLevel::Error);
                    self.toast(msg, false);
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
                // Worker ended without a terminal message.
                self.busy = false;
                self.busy_since = None;
                self.detecting = false;
                let msg =
                    "Background task ended unexpectedly. Check the log and try again.".to_string();
                self.push_log(msg.clone(), LogLevel::Error);
                self.toast(msg, false);
            }
            self.rx = None;
        } else {
            self.rx = Some(rx);
        }
    }

    fn set_theme(&mut self, kind: ThemeKind) {
        self.theme_kind = kind;
        self.pal = theme::palette(kind, self.glass);
        theme::apply_visuals(&self.ctx, &self.pal);
        self.state.theme = kind.label().into();
        platform::save_state(&self.state);
        platform::set_titlebar_theme(self.hwnd, kind == ThemeKind::Dark);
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
        // A short last row still spans the full width: tiles stretch
        // instead of leaving a dead column on the right.
        card_row(ui, p, count, 140.0, G3, |ui, i| {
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
                egui::FontId::new(17.0, egui::FontFamily::Name("Phosphor".into())),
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
                let badge = egui::Rect::from_min_size(
                    egui::Pos2::new(r.right() - tw - G4, r.top() + G1),
                    egui::vec2(tw + G4, 24.0),
                );
                painter.rect_filled(badge, 12.0, theme::tint(p, p.warning));
                painter.rect_stroke(
                    badge,
                    12.0,
                    Stroke::new(1.0_f32, p.warning.gamma_multiply(0.4)),
                );
                theme::paint_centered(painter, badge.center(), warn, font, p.warning);
            }
            // Big value, shrunk to the tile instead of elided.
            let vbase = 24.0;
            let vw = theme::text_width(ui, &tile.value, theme::font_id(F::Sb, vbase));
            let vsize = (vbase * (r.width() / vw.max(1.0)).min(1.0)).max(15.0);
            theme::paint_left_centered(
                painter,
                r.left(),
                r.top() + 54.0,
                &tile.value,
                theme::font_id(F::Sb, vsize),
                p.text,
            );
            if !tile.detail.is_empty() {
                theme::paint_elided(
                    painter,
                    egui::Rect::from_min_size(
                        egui::Pos2::new(
                            r.left(),
                            r.top() + if tile.chips.is_empty() { 72.0 } else { 64.0 },
                        ),
                        egui::vec2(r.width(), 20.0),
                    ),
                    &tile.detail,
                    theme::font_id(F::Reg, 13.0),
                    p.dim,
                    false,
                );
            }
            if !tile.chips.is_empty() {
                let mut x = r.left();
                let y = r.bottom() - 24.0;
                for text in &tile.chips {
                    let font = theme::font_id(F::Med, 11.5);
                    let tw = theme::text_width(ui, text, font.clone());
                    let w = tw + G3;
                    if x + w > r.right() {
                        break;
                    }
                    let rect =
                        egui::Rect::from_min_size(egui::Pos2::new(x, y), egui::vec2(w, 24.0));
                    painter.rect_filled(rect, 12.0, p.raised);
                    painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, p.border));
                    theme::paint_centered(painter, rect.center(), text, font, p.dim);
                    x += w + G1;
                }
            }
        });
    }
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
        card_row(ui, p, count, 92.0, G2, |ui, i| {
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
                egui::FontId::new(17.0, egui::FontFamily::Name("Phosphor".into())),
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
            let vbase = 17.0;
            let vw = theme::text_width(ui, &tile.value, theme::font_id(F::Sb, vbase));
            let vsize = (vbase * (text_w / vw.max(1.0)).min(1.0)).max(13.0);
            theme::paint_left_centered(
                painter,
                text_x,
                r.top() + 30.0,
                &tile.value,
                theme::font_id(F::Sb, vsize),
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
            egui::FontId::new(13.0, egui::FontFamily::Name("Phosphor".into())),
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
        if self.already_running {
            self.already_running_ui(ctx);
            return;
        }
        self.poll();
        self.poll_update();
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

        // Closing mid-apply asks first.
        if ctx.input(|i| i.viewport().close_requested()) && self.busy && !self.close_confirmed {
            self.modal = Modal::CloseBusy;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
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

        self.sidebar(ctx);
        self.status_bar(ctx);
        self.header(ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: G5,
                        right: G5,
                        top: G4,
                        bottom: G4,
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
                            let avail = (ui.available_width() - theme::SCROLL_GUTTER).max(0.0);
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
    }
}

impl App {
    fn already_running_ui(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.base))
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                let card = egui::Rect::from_center_size(full.center(), egui::vec2(420.0, 260.0));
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

    fn sidebar(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        egui::SidePanel::left("sidebar")
            .exact_width(SIDEBAR_W)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin::same(G2)),
            )
            .show(ctx, |ui| {
                let compact = ui.available_height() < 720.0;
                // Brand lockup: atom badge over one-line wordmark, the
                // two halves measured and centred as one group.
                let (brand_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), if compact { 66.0 } else { 84.0 }),
                    egui::Sense::hover(),
                );
                let painter = ui.painter();
                let badge = egui::Rect::from_center_size(
                    egui::Pos2::new(
                        brand_rect.center().x,
                        brand_rect.top() + if compact { 20.0 } else { 24.0 },
                    ),
                    egui::vec2(44.0, 44.0),
                );
                painter.circle_filled(badge.center(), 26.0, p.glow.gamma_multiply(0.35));
                painter.image(
                    self.logo.id(),
                    badge,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                let word_font = theme::font_id(F::Sb, 14.0);
                let aether_w = theme::text_width(ui, "Aether", word_font.clone());
                let mode_w = theme::text_width(ui, "Mode", word_font.clone());
                let word_x = brand_rect.center().x - (aether_w + mode_w) * 0.5;
                let word_y = brand_rect.top() + if compact { 50.0 } else { 64.0 };
                theme::paint_left_centered(
                    painter,
                    word_x,
                    word_y,
                    "Aether",
                    word_font.clone(),
                    p.text,
                );
                theme::paint_left_centered(
                    painter,
                    word_x + aether_w,
                    word_y,
                    "Mode",
                    word_font,
                    p.accent_text,
                );
                ui.add_space(if compact { G1 } else { G3 });

                for (tab, glyph) in [
                    (Tab::Dashboard, icons::ATOM),
                    (Tab::Scan, icons::MAGNIFYING_GLASS),
                    (Tab::Settings, icons::GEAR),
                    (Tab::Log, icons::SCROLL),
                    (Tab::Diagnostics, icons::STETHOSCOPE),
                    (Tab::About, icons::INFO),
                ] {
                    if theme::nav_row(ui, &p, glyph, tab.title(), self.tab == tab).clicked() {
                        self.tab = tab;
                        ui.ctx().request_repaint();
                        if tab != Tab::Scan && self.first_run {
                            self.first_run = false;
                            self.state.scan_seen = true;
                        }
                        self.state.tab = tab.id_label().into();
                        platform::save_state(&self.state);
                    }
                    ui.add_space(if compact { 2.0 } else { G1 });
                }

                // Footer pinned to the bottom: theme switch + label as
                // one centred group, credit buttons, version. Every row
                // is an exact rect so all three share one centre line.
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    let full_w = ui.available_width();
                    let (vrow, _) =
                        ui.allocate_exact_size(egui::vec2(full_w, 16.0), egui::Sense::hover());
                    theme::paint_centered(
                        ui.painter(),
                        vrow.center(),
                        &format!("v{APP_VERSION}"),
                        theme::font_id(F::Reg, 11.0),
                        p.faint,
                    );
                    ui.add_space(G1);
                    let (brow, _) =
                        ui.allocate_exact_size(egui::vec2(full_w, 16.0), egui::Sense::hover());
                    theme::paint_centered(
                        ui.painter(),
                        brow.center(),
                        "by iK4w4",
                        theme::font_id(F::Reg, 11.0),
                        p.faint,
                    );
                    ui.add_space(G2);
                    let (crow, _) =
                        ui.allocate_exact_size(egui::vec2(full_w, 32.0), egui::Sense::hover());
                    let btn = 32.0;
                    let group_w = btn * 2.0 + G2;
                    let gx = crow.center().x - group_w * 0.5;
                    for (i, (glyph, hover, url)) in [
                        (
                            icons::GITHUB_LOGO,
                            "GitHub iK4w4\nhttps://github.com/iK4w4",
                            "https://github.com/iK4w4",
                        ),
                        (
                            icons::PAPER_PLANE_TILT,
                            "Telegram @AskKawaBot\nhttps://t.me/AskKawaBot",
                            "https://t.me/AskKawaBot",
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let rect = egui::Rect::from_min_size(
                            egui::Pos2::new(gx + i as f32 * (btn + G2), crow.top()),
                            egui::vec2(btn, btn),
                        );
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(rect)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        let resp =
                            theme::icon_button(&mut child, &p, BtnKind::Ghost, glyph, btn, true)
                                .on_hover_text(hover);
                        if resp.clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                    }
                    ui.add_space(G3);
                    // Switch + label group: label left, switch right,
                    // centred together on the sidebar centre line.
                    let (trow, _) = ui.allocate_exact_size(
                        egui::vec2(full_w, theme::H_SWITCH),
                        egui::Sense::hover(),
                    );
                    let label = if self.theme_kind == ThemeKind::Dark {
                        "Dark"
                    } else {
                        "Light"
                    };
                    let label_font = theme::font_id(F::Med, 12.0);
                    let label_w = theme::text_width(ui, label, label_font.clone());
                    let group_w = label_w + G2 + theme::W_SWITCH;
                    let gx = trow.center().x - group_w * 0.5;
                    theme::paint_left_centered(
                        ui.painter(),
                        gx,
                        trow.center().y,
                        label,
                        label_font,
                        p.dim,
                    );
                    let sw_rect = egui::Rect::from_min_size(
                        egui::Pos2::new(gx + label_w + G2, trow.top()),
                        egui::vec2(theme::W_SWITCH, theme::H_SWITCH),
                    );
                    let mut light = self.theme_kind == ThemeKind::Light;
                    // Child allocation (same pattern as the credit
                    // buttons): a bare interact in the bottom-up footer
                    // never received clicks.
                    let mut sw_child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(trow)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    let (_, sw) = sw_child.allocate_exact_size(trow.size(), egui::Sense::click());
                    let t = ui.ctx().animate_bool(egui::Id::new("theme-switch"), light);
                    theme::paint_switch(ui.painter(), sw_rect, &p, t, true, sw.has_focus());
                    if sw.clicked() {
                        light = !light;
                        self.set_theme(if light {
                            ThemeKind::Light
                        } else {
                            ThemeKind::Dark
                        });
                    }
                    if sw.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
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
                        left: G5,
                        right: G5,
                        top: G2,
                        bottom: G2,
                    }),
            )
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                let painter = ui.painter();
                theme::paint_left_centered(
                    painter,
                    full.left(),
                    full.center().y - 4.0,
                    self.tab.title(),
                    theme::font_id(F::Sb, 20.0),
                    p.text,
                );
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        egui::Pos2::new(full.left(), full.center().y + 12.0),
                        egui::vec2(36.0, 3.0),
                    ),
                    1.5,
                    p.reactor,
                );
                // Chips, laid out right-to-left inside the remaining width.
                let mut right = full.right();
                let chip = |ui: &mut egui::Ui, glyph: &str, text: &str, right: &mut f32| -> bool {
                    let font = theme::font_id(F::Med, 12.0);
                    let tw = theme::text_width(ui, text, font);
                    let w = tw + 14.0 + G2 + G3 * 2.0;
                    if *right - w < full.left() + 200.0 {
                        return false;
                    }
                    let rect = egui::Rect::from_min_size(
                        egui::Pos2::new(*right - w, full.center().y - H_CHIP * 0.5),
                        egui::vec2(w, H_CHIP),
                    );
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    theme::chip(&mut child, &p, Some(glyph), text);
                    *right -= w + G2;
                    true
                };
                if self.demo_seed {
                    chip(ui, icons::INFO, "Demo", &mut right);
                }
                match &self.hw {
                    Some(hw) => {
                        chip(
                            ui,
                            icons::SHIELD_CHECK,
                            if hw.elevated {
                                "Admin: Yes"
                            } else {
                                "Admin: No"
                            },
                            &mut right,
                        );
                        let (glyph, text) = match (hw.on_ac, hw.battery_percent) {
                            (Some(true), Some(b)) => (icons::PLUG_CHARGING, format!("AC {b}%")),
                            (Some(true), None) => (icons::PLUG, "AC".to_string()),
                            (Some(false), Some(b)) => {
                                (icons::BATTERY_HIGH, format!("Battery {b}%"))
                            }
                            (Some(false), None) => (icons::BATTERY_HIGH, "Battery".to_string()),
                            (None, Some(b)) => (icons::BATTERY_HIGH, format!("{b}%")),
                            (None, None) => (icons::BATTERY_HIGH, "Power unknown".to_string()),
                        };
                        chip(ui, glyph, &text, &mut right);
                        // Short machine name (brand + product), measured
                        // whole: it is shown complete or not at all, never
                        // cut with an ellipsis.
                        let model = short_machine_name(&hw.manufacturer, &hw.model);
                        let glyph = match hw.machine_kind() {
                            ChassisKind::Desktop => icons::DESKTOP_TOWER,
                            ChassisKind::Handheld => icons::GAME_CONTROLLER,
                            _ => icons::LAPTOP,
                        };
                        chip(ui, glyph, &model, &mut right);
                    }
                    None => {
                        chip(ui, icons::LAPTOP, "Scanning...", &mut right);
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
                        left: G5,
                        right: G5,
                        top: G1,
                        bottom: G1,
                    }),
            )
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                let (dot, text) = if self.busy {
                    (p.accent, self.progress_label.clone())
                } else if let Some(t) = &self.toast {
                    (if t.ok { p.success } else { p.danger }, t.text.clone())
                } else if self.detecting {
                    (p.accent, "Scanning this machine...".to_string())
                } else {
                    (
                        p.success,
                        format!(
                            "Ready. Current mode: {}.{}",
                            self.current.label(),
                            match &self.hw {
                                Some(h) if h.elevated => String::new(),
                                Some(_) => " Not running as administrator.".to_string(),
                                None => String::new(),
                            }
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
        let w = (tw + 16.0 + G2 + G4 * 2.0).min(520.0);
        egui::Area::new(egui::Id::new("toast"))
            .order(egui::Order::Foreground)
            .anchor(
                egui::Align2::CENTER_BOTTOM,
                egui::vec2(0.0, -(H_STATUS + G4)),
            )
            .interactable(false)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 44.0), egui::Sense::hover());
                let painter = ui.painter();
                theme::raised_surface(painter, rect, R_CTRL, &p, p.raised, p.border_strong, 4.0);
                theme::paint_centered(
                    painter,
                    egui::Pos2::new(rect.left() + G4 + 8.0, rect.center().y),
                    glyph,
                    egui::FontId::new(17.0, egui::FontFamily::Name("Phosphor".into())),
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
        let stale = match self.modal {
            Modal::MaxOnBattery => {
                self.busy || self.hw.as_ref().map(|h| h.on_ac) != Some(Some(false))
            }
            Modal::Rollback => self.busy || !self.has_backup(),
            Modal::Reset | Modal::ReloadSettings => self.busy,
            Modal::CloseBusy => !self.busy,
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
                "All rules return to the safe defaults and are saved. Your current settings file is overwritten.".to_string(),
                "Reset settings",
                BtnKind::DangerFilled,
            ),
            Modal::MaxOnBattery => (
                "Apply Maximum on battery?",
                "This machine is not plugged in. Maximum keeps full boost, no parking and full brightness, so the battery will drain fast. Efficient is recommended on battery.".to_string(),
                "Apply Maximum anyway",
                BtnKind::Primary,
            ),
            Modal::CloseBusy => (
                "Apply still running",
                "A mode is being applied right now. Closing now can leave settings half-applied. Wait for it to finish, or close anyway.".to_string(),
                "Close anyway",
                BtnKind::DangerFilled,
            ),
            Modal::ReloadSettings => (
                "Reload settings from file?",
                "You have unsaved changes. Reloading from the file discards them.".to_string(),
                "Reload and discard",
                BtnKind::DangerFilled,
            ),
            Modal::None => unreachable!(),
        };
        let mut close_modal = false;
        let mut confirmed = false;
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
                    .shadow(egui::epaint::Shadow {
                        offset: egui::vec2(0.0, 12.0),
                        blur: 32.0,
                        spread: 0.0,
                        color: p.shadow,
                    }),
            )
            .min_width(440.0)
            .max_width(440.0)
            .show(ctx, |ui| {
                ui.set_width(440.0 - G5 * 2.0);
                ui.label(theme::rt(title, F::Sb, 16.0, p.text));
                ui.add_space(G2);
                ui.label(theme::rt(body, F::Reg, 13.5, p.dim));
                ui.add_space(G5);
                ui.horizontal(|ui| {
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
                    if confirm.clicked() {
                        confirmed = true;
                        close_modal = true;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
                        if confirm.has_focus() {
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
            if confirmed {
                match modal {
                    Modal::Rollback => self.rollback_async(),
                    Modal::Reset => {
                        self.cfg = Config::default();
                        self.useful_text = list_to_text(&self.cfg.useful_startup_apps);
                        self.junk_text = list_to_text(&self.cfg.junk_startup_apps);
                        self.gpu_text = list_to_text(&self.cfg.high_performance_gpu_apps);
                        match self.save_settings() {
                            Ok(_) => {
                                self.push_log(
                                    "Settings reset to safe defaults.".into(),
                                    LogLevel::Ok,
                                );
                                self.toast("Settings reset to defaults.".into(), true);
                            }
                            Err(e) => self.toast(format!("Reset could not be saved: {e}"), false),
                        }
                    }
                    Modal::ReloadSettings => self.reload_settings_from_file(),
                    Modal::MaxOnBattery => self.apply(Mode::Maximum),
                    Modal::CloseBusy => {
                        self.close_confirmed = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Modal::None => {}
                }
            }
        }
    }
}

// ---------------------------------------------------------------- dashboard
impl App {
    /// Machine scan, remade for skimming: hero summary, hardware tile grid,
    /// Maximum vs Efficient in two plain columns, plan and app chips.
    /// Full width at every window size; nothing is a paragraph wall.
    fn scan_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let hw = self.hw.clone();
        let scanning = self.detecting && hw.is_none();
        let width = ui.available_width();

        let Some(hw) = hw else {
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
                        ui.add(egui::Spinner::new().color(p.accent).size(18.0));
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
                    "{} stick{}{}{}{}",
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
                        _ => "Power source unknown".into(),
                    } + &match (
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
        let max_rows = mode_plan(&hw, &self.cfg, Mode::Maximum);
        let eff_rows = mode_plan(&hw, &self.cfg, Mode::Efficient);
        let plan_h = PAD_CARD * 2.0 + 52.0 + G3 + max_rows.len() as f32 * 36.0 + G2;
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
        let bottom = |ui: &mut egui::Ui, left: bool| {
            if left {
                theme::card_title(
                    ui,
                    &p,
                    icons::LIST_BULLETS,
                    "Power plans",
                    "New plan per mode. Your old plan stays for rollback.",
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
                        for app in &hw.discovered_apps {
                            theme::chip(ui, &p, None, &app.name);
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
        };
        if width >= 980.0 {
            ui.horizontal_top(|ui| {
                let col_w = (width - G3 - G2 * 2.0) / 2.0;
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    theme::card(ui, &p, |ui| bottom(ui, true));
                });
                ui.add_space(G3);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    theme::card(ui, &p, |ui| bottom(ui, false));
                });
            });
        } else {
            theme::card(ui, &p, |ui| bottom(ui, true));
            ui.add_space(G3);
            theme::card(ui, &p, |ui| bottom(ui, false));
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
                    "Re-scan"
                },
                0.0,
                H_CTRL + G1,
                !self.busy && !self.detecting,
            )
            .clicked()
            {
                self.detect_async();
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
                self.tab = Tab::Dashboard;
                ui.ctx().request_repaint();
                self.first_run = false;
                self.state.scan_seen = true;
                platform::save_state(&self.state);
            }
            ui.label(theme::rt(
                "Nothing changes until you press Apply.",
                F::Reg,
                13.0,
                p.faint,
            ));
        });
    }

    fn dashboard(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let hw = self.hw.clone();
        let elevated = hw.as_ref().map(|h| h.elevated).unwrap_or(false);
        let on_battery = hw.as_ref().map(|h| h.on_ac == Some(false)).unwrap_or(false);
        let portable = hw
            .as_ref()
            .map(|h| h.machine_kind().is_portable())
            .unwrap_or(true);
        let width = ui.available_width();
        let side_by_side = width >= 760.0;

        // Derived, honest hero facts.
        let target_hz = hw
            .as_ref()
            .and_then(|h| choose_refresh(self.target, &self.cfg, &h.display_rates_hz));
        let brightness = match self.target {
            Mode::Maximum => self.cfg.maximum_brightness,
            Mode::Efficient => self.cfg.efficient_brightness,
        };
        let vendor_label = match &hw {
            Some(h) => vendor_profile_label(
                h.brand(),
                h.machine_kind(),
                self.target,
                self.cfg.show_vendor_guidance,
            ),
            None => "manual vendor profile".into(),
        };
        let (headline, summary) =
            hero_copy(self.target, portable, target_hz, brightness, &vendor_label);
        let ring = ring_state(
            self.busy,
            self.progress,
            self.last_report.as_ref().map(|r| r.verify_ok),
            self.last_report.as_ref().map(|r| r.verify_checked),
        );
        // Direct fraction: animate_value_with_time requests repaints at
        // display rate while easing, which at one sample a second kept
        // the whole window repainting near-continuously.
        let ring_fraction = ring.fraction;
        let mode_word = if self.detecting && hw.is_none() {
            "SCANNING".to_string()
        } else {
            self.current.label().to_uppercase()
        };
        let ring_sub = {
            let mut parts: Vec<String> = Vec::new();
            if let Some(h) = &hw {
                if h.display_current_hz > 0 {
                    parts.push(format!("{} Hz", h.display_current_hz));
                }
            }
            // Ring describes the current mode, not the selected target.
            let current_vendor = match (&hw, self.current) {
                (Some(h), CurrentMode::Maximum) => vendor_profile_label(
                    h.brand(),
                    h.machine_kind(),
                    Mode::Maximum,
                    self.cfg.show_vendor_guidance,
                ),
                (Some(h), CurrentMode::Efficient) => vendor_profile_label(
                    h.brand(),
                    h.machine_kind(),
                    Mode::Efficient,
                    self.cfg.show_vendor_guidance,
                ),
                _ => vendor_label.clone(),
            };
            parts.push(
                match current_vendor.as_str() {
                    "no laptop vendor profile" => "Desktop",
                    "vendor guidance off in Settings" => "Profile off",
                    _ => "Manual",
                }
                .into(),
            );
            parts.push("Fan off".into());
            parts.join(" · ")
        };

        // ---- Hero: reactor ring left, headline + pills + apply right.
        // Heights are exact and the right column distributes its slack
        // evenly between blocks, so there is no dead space at any width.
        let hero_h = if width >= 1020.0 {
            H_HERO
        } else if side_by_side {
            456.0
        } else {
            720.0
        };
        let (hero_rect, _) =
            ui.allocate_exact_size(egui::vec2(width, hero_h), egui::Sense::hover());
        ui.painter().add(theme::card_shape(hero_rect, &p));
        let inner = hero_rect.shrink(PAD_CARD);
        let ring_col_w = if side_by_side {
            (inner.width() * 0.36).clamp(288.0, 368.0)
        } else {
            inner.width()
        };
        let ring_col_h = if side_by_side { inner.height() } else { 320.0 };
        // Since (top) and Arc (bottom) share the column's left edge; the
        // ring is centred in the space between them.
        let label_h = 20.0;
        let ring_d = ring_col_w
            .min(ring_col_h - label_h * 2.0 - G2)
            .min(theme::RING_MAX);
        let ring_rect = egui::Rect::from_center_size(
            egui::Pos2::new(
                inner.left() + ring_col_w * 0.5,
                inner.top() + ring_col_h * 0.5,
            ),
            egui::vec2(ring_d, ring_d),
        );
        let ring_resp = ui.interact(
            ring_rect,
            ui.id().with("reactor-ring-hover"),
            egui::Sense::hover(),
        );
        {
            let painter = ui.painter();
            let ring_color = match self.current {
                CurrentMode::Efficient => p.success,
                CurrentMode::Mixed => p.warning,
                _ => p.reactor,
            };
            theme::paint_reactor_ring(
                painter,
                ring_rect,
                &p,
                ring_fraction,
                ring_color,
                ring_resp.hovered(),
            );
            let center = ring_rect.center();
            // Mode word scaled to the measured inner diameter: it always
            // keeps clear air between the letters and the ring.
            let inner_r = theme::ring_inner_radius(ring_rect);
            let inner_d = inner_r * 2.0;
            // Chord width at a given offset from the ring centre: text
            // must fit the chord where it actually sits, not the full
            // inner diameter, or its ends touch the ring stroke.
            let chord = |dy: f32| 2.0 * (inner_r * inner_r - dy * dy).max(0.0).sqrt() * 0.92;
            let base_size = 40.0;
            let word_w = theme::text_width(ui, &mode_word, theme::font_id(F::Sb, base_size));
            let word_size =
                (base_size * (chord(28.0) / word_w.max(1.0)).min(1.0)).clamp(24.0, 40.0);
            theme::paint_centered(
                painter,
                egui::Pos2::new(center.x, center.y - 28.0),
                &mode_word,
                theme::font_id(F::Sb, word_size),
                p.text,
            );
            painter.rect_filled(
                egui::Rect::from_center_size(
                    egui::Pos2::new(center.x, center.y + 2.0),
                    egui::vec2((inner_d * 0.52).min(120.0), 2.0),
                ),
                1.0,
                ring_color.gamma_multiply(0.7),
            );
            theme::paint_centered(
                painter,
                egui::Pos2::new(center.x, center.y + 20.0),
                "P O W E R   M O D E",
                theme::font_id(F::Med, 11.5),
                p.dim,
            );
            // Sub-line shrinks to fit the chord, never elides.
            let sub_base = 12.5;
            let sub_w = theme::text_width(ui, &ring_sub, theme::font_id(F::Reg, sub_base));
            let sub_size = (sub_base * (chord(42.0) / sub_w.max(1.0)).min(1.0)).max(9.5);
            theme::paint_centered(
                painter,
                egui::Pos2::new(center.x, center.y + 42.0),
                &ring_sub,
                theme::font_id(F::Reg, sub_size),
                p.faint,
            );
            // Arc meaning, aligned with Since on the column's left edge.
            painter.circle_filled(
                egui::Pos2::new(inner.left() + 4.0, inner.top() + ring_col_h - label_h * 0.5),
                3.0,
                ring_color,
            );
            theme::paint_left_centered(
                painter,
                inner.left() + G3,
                inner.top() + ring_col_h - label_h * 0.5,
                &ring.label,
                theme::font_id(F::Reg, 12.0),
                p.dim,
            );
            if let Some(last) = &self.state.last_mode {
                if last == self.current.label() && !self.state.last_apply_time.is_empty() {
                    theme::paint_left_centered(
                        painter,
                        inner.left() + G3,
                        inner.top() + label_h * 0.5,
                        &format!("Since {}", self.state.last_apply_time),
                        theme::font_id(F::Reg, 12.0),
                        p.faint,
                    );
                }
            }
        }

        // Right hero column.
        let right_rect = if side_by_side {
            egui::Rect::from_min_max(
                egui::Pos2::new(inner.left() + ring_col_w + G4, inner.top()),
                inner.max,
            )
        } else {
            egui::Rect::from_min_max(
                egui::Pos2::new(inner.left(), inner.top() + ring_col_h + G3),
                inner.max,
            )
        };
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        right.set_clip_rect(ui.clip_rect().intersect(right_rect));
        right.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
        {
            let ui = &mut right;
            let head_h = theme::wrapped_height(
                ui,
                &headline,
                theme::font_id(F::Sb, 30.0),
                ui.available_width(),
            )
            .max(36.0);
            let sum_h = theme::wrapped_height(
                ui,
                &summary,
                theme::font_id(F::Reg, 13.5),
                ui.available_width(),
            )
            .max(20.0);
            let caption_h = if hw.is_some() && !elevated {
                32.0
            } else {
                20.0
            };
            let fixed = 16.0 + head_h + sum_h + theme::H_SEG + 52.0 + theme::H_APPLY + caption_h;
            let gap = ((right_rect.height() - fixed) / 6.0).clamp(G1, G6);
            // Eyebrow.
            let (eb, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::Pos2::new(eb.left(), eb.center().y - 1.0),
                    egui::vec2(24.0, 2.0),
                ),
                1.0,
                p.reactor,
            );
            theme::paint_left_centered(
                ui.painter(),
                eb.left() + 32.0,
                eb.center().y,
                "R E A C T O R   C O C K P I T",
                theme::font_id(F::Sb, 11.5),
                p.accent_text,
            );
            ui.add_space(gap);
            let (hr, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), head_h),
                egui::Sense::hover(),
            );
            theme::paint_wrapped(
                ui.painter(),
                hr,
                &headline,
                theme::font_id(F::Sb, 30.0),
                p.text,
            );
            ui.add_space(gap);
            let (sr, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), sum_h),
                egui::Sense::hover(),
            );
            theme::paint_wrapped(
                ui.painter(),
                sr,
                &summary,
                theme::font_id(F::Reg, 13.5),
                p.dim,
            );
            ui.add_space(gap);

            // Segmented pills + verified badge side by side.
            let row_w = ui.available_width();
            let badge_w = if row_w >= 600.0 { 156.0 } else { 0.0 };
            let pills_w = row_w - badge_w - if badge_w > 0.0 { G4 } else { 0.0 };
            let (row_rect, _) =
                ui.allocate_exact_size(egui::vec2(row_w, theme::H_SEG), egui::Sense::hover());
            let mut pills_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_size(
                        row_rect.min,
                        egui::vec2(pills_w, theme::H_SEG),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            if let Some(left) = theme::segmented_pills(
                &mut pills_ui,
                &p,
                icons::LIGHTNING,
                "MAXIMUM",
                "Peak Performance",
                icons::LEAF,
                "EFFICIENT",
                "Balanced · Quiet",
                self.target == Mode::Maximum,
                !self.busy,
            ) {
                self.target = if left { Mode::Maximum } else { Mode::Efficient };
            }
            if badge_w > 0.0 {
                let badge = egui::Rect::from_min_size(
                    egui::Pos2::new(row_rect.right() - badge_w, row_rect.top()),
                    egui::vec2(badge_w, theme::H_SEG),
                );
                let painter = ui.painter();
                // Divider between pills and badge, centred in the gap.
                painter.line_segment(
                    [
                        egui::Pos2::new(badge.left() - G2, badge.top() + G2),
                        egui::Pos2::new(badge.left() - G2, badge.bottom() - G2),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );
                match &self.last_report {
                    Some(r) if r.verify_checked > 0 => {
                        let ok_all = r.verify_ok == r.verify_checked;
                        let color = if ok_all { p.success } else { p.warning };
                        let cy = badge.center().y - 10.0;
                        painter.circle_stroke(
                            egui::Pos2::new(badge.left() + 20.0, cy),
                            16.0,
                            Stroke::new(2.5_f32, color),
                        );
                        theme::paint_centered(
                            painter,
                            egui::Pos2::new(badge.left() + 20.0, cy),
                            if ok_all { icons::CHECK } else { icons::WARNING },
                            egui::FontId::new(18.0, egui::FontFamily::Name("Phosphor".into())),
                            color,
                        );
                        theme::paint_left_centered(
                            painter,
                            badge.left() + 44.0,
                            cy - 10.0,
                            if ok_all { "Verified" } else { "Mismatches" },
                            theme::font_id(F::Med, 12.0),
                            p.dim,
                        );
                        theme::paint_left_centered(
                            painter,
                            badge.left() + 44.0,
                            cy + 10.0,
                            &format!("{}/{}", r.verify_ok, r.verify_checked),
                            theme::font_id(F::Sb, 22.0),
                            p.accent_text,
                        );
                        // Dot row aligned under the text column, spanning
                        // exactly to the badge's right edge.
                        let dots = r.verify_checked.min(12);
                        if dots > 1 {
                            let count_w = theme::text_width(
                                ui,
                                &format!("{}/{}", r.verify_ok, r.verify_checked),
                                theme::font_id(F::Sb, 22.0),
                            );
                            let x0 = badge.left() + 46.0;
                            let x1 = (x0 + count_w).min(badge.right() - 4.0);
                            // Any failure leaves at least the last dot
                            // unfilled: 25/26 must not read as full.
                            let filled_count = if ok_all {
                                dots
                            } else {
                                (((r.verify_ok as f32 / r.verify_checked as f32) * dots as f32)
                                    .floor() as usize)
                                    .min(dots - 1)
                            };
                            for i in 0..dots {
                                let filled = i < filled_count;
                                painter.circle_filled(
                                    egui::Pos2::new(
                                        x0 + (x1 - x0) * (i as f32 / (dots - 1) as f32),
                                        badge.bottom() - 8.0,
                                    ),
                                    2.0,
                                    if filled { p.reactor } else { p.reactor_dim },
                                );
                            }
                        }
                    }
                    _ => {
                        let cy = badge.center().y - 10.0;
                        painter.circle_stroke(
                            egui::Pos2::new(badge.left() + 20.0, cy),
                            16.0,
                            Stroke::new(2.0_f32, p.faint),
                        );
                        theme::paint_centered(
                            painter,
                            egui::Pos2::new(badge.left() + 20.0, cy),
                            icons::INFO,
                            egui::FontId::new(16.0, egui::FontFamily::Name("Phosphor".into())),
                            p.faint,
                        );
                        theme::paint_wrapped(
                            painter,
                            egui::Rect::from_min_size(
                                egui::Pos2::new(badge.left() + 44.0, badge.top() + G2),
                                egui::vec2(badge_w - 44.0, theme::H_SEG - G2),
                            ),
                            "Not verified yet. Apply a mode.",
                            theme::font_id(F::Reg, 12.0),
                            p.dim,
                        );
                    }
                }
            }
            ui.add_space(gap);

            // Derived stat row: equal columns, divider on each column
            // boundary, same inset for every column after the first.
            let profile_stat = match vendor_label.as_str() {
                "no laptop vendor profile" => "None".to_string(),
                "vendor guidance off in Settings" => "Profile off".to_string(),
                "manual vendor profile" => "Manual".to_string(),
                other => other.to_string(),
            };
            // Second stat: brightness where a panel backlight exists,
            // the honest GPU state on a desktop (never a fake value).
            let gpu_stat = match &hw {
                Some(h) => {
                    match gpu_state(h.machine_kind(), &h.gpus, &h.display_gpus, &self.sensors) {
                        GpuState::Active | GpuState::Integrated => "Active".into(),
                        GpuState::NotMeasured => "Not measured".into(),
                        GpuState::None => "Unknown".into(),
                    }
                }
                None => "Scanning".into(),
            };
            let fan_label = fan_boost_label();
            let stats: [(&str, String); 4] = [
                (
                    "REFRESH",
                    target_hz
                        .map(|h| format!("{h} Hz"))
                        .unwrap_or_else(|| "Panel".into()),
                ),
                if portable {
                    ("BRIGHTNESS", format!("{brightness}%"))
                } else {
                    ("GPU", gpu_stat)
                },
                ("PROFILE", profile_stat),
                ("FAN", fan_label),
            ];
            let stat_w = ui.available_width() / 4.0;
            let (stats_rect, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 52.0), egui::Sense::hover());
            for (i, (label, value)) in stats.iter().enumerate() {
                let col_x = stats_rect.left() + i as f32 * stat_w;
                if i > 0 {
                    ui.painter().line_segment(
                        [
                            egui::Pos2::new(col_x, stats_rect.top() + G1),
                            egui::Pos2::new(col_x, stats_rect.bottom() - G1),
                        ],
                        Stroke::new(1.0_f32, p.border),
                    );
                }
                let text_x = col_x + if i > 0 { G3 } else { 0.0 };
                let text_w = stat_w - if i > 0 { G3 } else { 0.0 } - G2;
                theme::paint_left_centered(
                    ui.painter(),
                    text_x,
                    stats_rect.top() + 10.0,
                    label,
                    theme::font_id(F::Sb, 10.5),
                    p.faint,
                );
                // Value shrinks to its column instead of eliding.
                let vbase = 17.0;
                let vw = theme::text_width(ui, value, theme::font_id(F::Sb, vbase));
                let vsize = (vbase * (text_w / vw.max(1.0)).min(1.0)).max(10.0);
                theme::paint_left_centered(
                    ui.painter(),
                    text_x,
                    stats_rect.top() + 36.0,
                    value,
                    theme::font_id(F::Sb, vsize),
                    p.text,
                );
            }
            ui.add_space(gap);

            // Giant APPLY with progress in place.
            let apply_enabled = !self.busy && !self.detecting && hw.is_some() && elevated;
            let label = match self.target {
                Mode::Maximum => "APPLY MAXIMUM",
                Mode::Efficient => "APPLY EFFICIENT",
            };
            let resp = theme::apply_button(
                ui,
                &p,
                label,
                apply_enabled,
                if self.busy { Some(self.progress) } else { None },
                &self.progress_label.clone(),
            );
            let resp = if hw.is_some() && !elevated {
                resp.on_hover_text("Relaunch as administrator first")
            } else {
                resp
            };
            if resp.clicked() {
                if self.target == Mode::Maximum && on_battery {
                    self.modal = Modal::MaxOnBattery;
                } else {
                    let mode = self.target;
                    self.apply(mode);
                }
            }
            ui.add_space(gap);
            // Caption centred under the button, same centre line.
            if hw.is_some() && !elevated {
                ui.horizontal_wrapped(|ui| {
                    ui.label(theme::icon_rt(
                        icons::SHIELD_WARNING,
                        false,
                        15.0,
                        p.warning,
                    ));
                    ui.label(theme::rt(
                        "Not administrator. Applying is blocked.",
                        F::Med,
                        12.5,
                        p.warning,
                    ));
                    if theme::button_icon(
                        ui,
                        &p,
                        BtnKind::Secondary,
                        Some(icons::ARROW_CLOCKWISE),
                        "Relaunch as administrator",
                        0.0,
                        H_CTRL_SM,
                        !self.busy,
                    )
                    .clicked()
                    {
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
                });
            } else {
                let (caption, color) = if on_battery && self.target == Mode::Maximum {
                    (
                        "On battery: Maximum drains fast. Efficient is recommended.",
                        p.warning,
                    )
                } else if on_battery && self.target == Mode::Efficient {
                    ("On battery: Efficient is the right mode.", p.success)
                } else if self.settings_dirty() {
                    (
                        "Unsaved settings save first · backup taken · verified after.",
                        p.faint,
                    )
                } else {
                    (
                        "Settings save first · backup taken · every value verified after.",
                        p.faint,
                    )
                };
                let (cr, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), caption_h),
                    egui::Sense::hover(),
                );
                theme::paint_centered(
                    ui.painter(),
                    cr.center(),
                    caption,
                    theme::font_id(F::Reg, 12.5),
                    color,
                );
            }
        }
        ui.add_space(G4);

        // ---- Instrument strip: four arc gauges, real data only.
        self.gauge_strip(ui, &hw, width);
        ui.add_space(G4);

        // ---- Live graph + verified values.
        self.graph_and_table(ui, width, side_by_side);
        ui.add_space(G4);

        // ---- Detected machine + last apply: full-width skim cards.
        // No label/value walls, no values stranded at the far right.
        let hw_for_card = hw.clone();
        let report_for_card = self.last_report.clone();
        let state_last = self.state.last_mode.clone();
        let state_time = self.state.last_apply_time.clone();
        let tile_cols = if width >= 1240.0 {
            4
        } else if width >= 860.0 {
            3
        } else {
            2
        };
        theme::card(ui, &p, |ui| {
            Self::detected_card(ui, &p, &hw_for_card, tile_cols)
        });
        ui.add_space(G4);
        theme::card(ui, &p, |ui| {
            Self::last_apply_card(ui, &p, &report_for_card, &state_last, &state_time)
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
                !self.busy && !self.detecting,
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
                !self.busy && !self.detecting && has_backup,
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
            let label = if self.detecting { "Scanning..." } else { "Re-scan" };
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
                self.tab = Tab::Scan;
                self.detect_async();
            }
        });

        if self.busy {
            ui.add_space(G4);
            theme::card(ui, &p, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(p.accent).size(18.0));
                    ui.label(theme::rt(&self.progress_label, F::Med, 13.5, p.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let elapsed = self.busy_since.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                        ui.label(theme::rt(format!("{elapsed} s"), F::Reg, 12.5, p.faint));
                    });
                });
                ui.add_space(G3);
                theme::progress_bar(ui, &p, self.progress, p.reactor);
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
            if !report.manual.is_empty() {
                ui.add_space(G4);
                theme::card(ui, &p, |ui| {
                    theme::card_title(
                        ui,
                        &p,
                        icons::LIST_BULLETS,
                        "Manual checks",
                        "Only what the app cannot safely set itself.",
                    );
                    ui.add_space(G3);
                    if let Some(hw) = &self.hw {
                        let brand = hw.brand();
                        let vendor_manual = report.steps.iter().any(|s| {
                            s.name == "Vendor profile" || s.name == "Vendor profile (manual)"
                        });
                        if vendor_manual {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(theme::icon_rt(icons::INFO, false, 14.0, p.warning));
                                ui.label(theme::rt(brand.manual_notice(), F::Med, 12.5, p.warning));
                            });
                            ui.add_space(G2);
                        }
                    }
                    let manual_row = |ui: &mut egui::Ui, item: &str| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(theme::icon_rt(icons::CHECK, false, 16.0, p.success));
                            ui.add_space(G1);
                            ui.label(theme::rt(item, F::Reg, 13.5, p.dim));
                        });
                        ui.add_space(G2);
                    };
                    if ui.available_width() >= 980.0 && report.manual.len() > 1 {
                        let half = report.manual.len().div_ceil(2);
                        ui.horizontal_top(|ui| {
                            let col_w = (ui.available_width() - G3 - G2 * 2.0) / 2.0;
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                for item in &report.manual[..half] {
                                    manual_row(ui, item);
                                }
                            });
                            ui.add_space(G3);
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                for item in &report.manual[half..] {
                                    manual_row(ui, item);
                                }
                            });
                        });
                    } else {
                        for item in &report.manual {
                            manual_row(ui, item);
                        }
                    }
                });
            }
        }
    }

    fn detected_card(ui: &mut egui::Ui, p: &Palette, hw: &Option<Hardware>, cols: usize) {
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
                        value: format!("{} GB", h.ram_total_gb),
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
                            match h.on_ac {
                                Some(true) => "Plugged in".into(),
                                Some(false) => "On battery".into(),
                                None => "Source unknown".into(),
                            }
                        } else {
                            "Desktop".into()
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
            None => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(p.accent).size(16.0));
                    ui.add_space(G2);
                    ui.label(theme::rt("Scanning this machine...", F::Med, 14.0, p.dim));
                });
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
                        &format!("Manual checks: {}", r.manual.len()),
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
                        egui::FontId::new(22.0, egui::FontFamily::Name("Phosphor".into())),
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
                    theme::paint_left_centered(
                        ui.painter(),
                        strip.left() + 48.0,
                        strip.center().y + 12.0,
                        "Read back exact after apply. Drift check re-verifies any time.",
                        theme::font_id(F::Reg, 12.5),
                        p.dim,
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
    fn gauge_strip(&mut self, ui: &mut egui::Ui, hw: &Option<Hardware>, width: f32) {
        let p = self.pal;
        let s = self.sensors.clone();
        struct Gauge {
            glyph: &'static str,
            label: String,
            value: String,
            sub: String,
            fraction: Option<f32>,
            color: egui::Color32,
            /// Dashed-arc designed state (asleep / not measured), not a
            /// missing value.
            designed_idle: bool,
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
                        glyph: icons::CPU,
                        label: "CPU LOAD".into(),
                        value: format!("{l:.0}%"),
                        sub: format!("{cpu_name} · Windows"),
                        fraction: Some(gauge_fraction(l, 0.0, 100.0)),
                        color: p.reactor,
                        designed_idle: false,
                    },
                    None => Gauge {
                        glyph: icons::CPU,
                        label: "CPU LOAD".into(),
                        value: "Measuring".into(),
                        sub: format!("{cpu_name} · Windows"),
                        fraction: None,
                        color: p.faint,
                        designed_idle: true,
                    },
                },
                GaugeKind::Gpu => {
                    let featured = hw
                        .as_ref()
                        .and_then(|h| featured_gpu_with_display(&h.gpus, &h.display_gpus));
                    let name = featured
                        .as_deref()
                        .map(short_gpu_name)
                        .unwrap_or_else(|| "graphics".into());
                    let state = hw
                        .as_ref()
                        .map(|h| gpu_state(kind, &h.gpus, &h.display_gpus, &s))
                        .unwrap_or(GpuState::None);
                    match state {
                        GpuState::Active => match s.gpu_load_percent {
                            Some(l) => Gauge {
                                glyph: icons::GRAPHICS_CARD,
                                label: "GPU LOAD".into(),
                                value: format!("{l:.0}%"),
                                sub: format!("{name} · busiest engine"),
                                fraction: Some(gauge_fraction(l, 0.0, 100.0)),
                                color: p.reactor,
                                designed_idle: false,
                            },
                            None => Gauge {
                                glyph: icons::GRAPHICS_CARD,
                                label: "GPU".into(),
                                value: "Active".into(),
                                sub: format!("{name} · driving display"),
                                fraction: None,
                                color: p.success,
                                designed_idle: false,
                            },
                        },
                        GpuState::NotMeasured => Gauge {
                            glyph: icons::GRAPHICS_CARD,
                            label: "GPU".into(),
                            value: "Not measured".into(),
                            sub: format!("{name} · may be asleep, not polled"),
                            fraction: None,
                            color: p.faint,
                            designed_idle: true,
                        },
                        GpuState::Integrated => Gauge {
                            glyph: icons::GRAPHICS_CARD,
                            label: "GPU".into(),
                            value: "Active".into(),
                            sub: format!("{name} · integrated"),
                            fraction: None,
                            color: p.success,
                            designed_idle: false,
                        },
                        GpuState::None => Gauge {
                            glyph: icons::GRAPHICS_CARD,
                            label: "GPU".into(),
                            value: "Unknown".into(),
                            sub: "no GPU detected".into(),
                            fraction: None,
                            color: p.faint,
                            designed_idle: true,
                        },
                    }
                }
                GaugeKind::Battery => {
                    let pct = s
                        .battery_percent
                        .or_else(|| hw.as_ref().and_then(|h| h.battery_percent));
                    let on_ac = s.on_ac.or_else(|| hw.as_ref().and_then(|h| h.on_ac));
                    let health = hw.as_ref().and_then(|h| h.battery_health);
                    Gauge {
                        glyph: icons::BATTERY_HIGH,
                        label: "BATTERY".into(),
                        value: pct
                            .map(|b| format!("{b}%"))
                            .unwrap_or_else(|| "Unknown".into()),
                        sub: match (on_ac, s.discharge_watts, health) {
                            (Some(false), Some(w), _) => format!("Discharging · {w:.1} W"),
                            (Some(false), None, Some(h)) => {
                                format!("On battery · health {h}%")
                            }
                            (Some(false), None, None) => "On battery".into(),
                            (Some(true), _, Some(h)) => format!("Plugged in · health {h}%"),
                            (Some(true), _, None) => "Plugged in (AC)".into(),
                            _ => "Source unknown".into(),
                        },
                        fraction: pct.map(|b| gauge_fraction(b as f32, 0.0, 100.0)),
                        color: p.success,
                        designed_idle: pct.is_none(),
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
                        glyph: icons::MONITOR,
                        label: "DISPLAY".into(),
                        value: if hz > 0 {
                            format!("{hz} Hz")
                        } else {
                            "Unknown".into()
                        },
                        sub: if hz_max > 0 {
                            format!("Panel max {hz_max} Hz · no battery")
                        } else {
                            "No battery (desktop)".into()
                        },
                        fraction: if hz > 0 && hz_max > 0 {
                            Some(gauge_fraction(hz as f32, 0.0, hz_max as f32))
                        } else {
                            None
                        },
                        color: p.reactor,
                        designed_idle: hz == 0,
                    }
                }
                GaugeKind::Ram => match s.ram_used_percent {
                    Some(r) => Gauge {
                        glyph: icons::MEMORY,
                        label: "RAM".into(),
                        value: format!("{r:.0}%"),
                        sub: match (s.ram_used_gb, s.ram_total_gb) {
                            (Some(u), Some(t)) => format!("{u:.1} / {t:.0} GB used"),
                            _ => "Windows memory".into(),
                        },
                        fraction: Some(gauge_fraction(r, 0.0, 100.0)),
                        color: p.reactor,
                        designed_idle: false,
                    },
                    None => Gauge {
                        glyph: icons::MEMORY,
                        label: "RAM".into(),
                        value: "Measuring".into(),
                        sub: "Windows memory".into(),
                        fraction: None,
                        color: p.faint,
                        designed_idle: true,
                    },
                },
            }
        };
        let gauges = [make(plan[0]), make(plan[1]), make(plan[2]), make(plan[3])];
        let cols = if width >= 760.0 { 4 } else { 2 };
        let rows = 4 / cols;
        for row in 0..rows {
            if row > 0 {
                ui.add_space(G3);
            }
            card_row(ui, &p, cols, H_GAUGE_CARD, G3, |ui, i| {
                let g = &gauges[row * cols + i];
                let r = ui.max_rect();
                theme::paint_centered(
                    ui.painter(),
                    egui::Pos2::new(r.left() + 8.0, r.top() + 8.0),
                    g.glyph,
                    egui::FontId::new(16.0, egui::FontFamily::Name("Phosphor".into())),
                    p.accent_text,
                );
                theme::paint_left_centered(
                    ui.painter(),
                    r.left() + 24.0,
                    r.top() + 8.0,
                    &g.label,
                    theme::font_id(F::Sb, 11.5),
                    p.dim,
                );
                // Arc sized to the card: radius from the smaller of the
                // column width and the space between header and footer,
                // so every gauge has identical geometry and no dead ring.
                // The arc block (header, arc, footer) is centred as one
                // group in the card, so top and bottom air match.
                let radius = (theme::GAUGE_ARC * 0.5)
                    .min(r.width() * 0.5 - G2)
                    .min(r.height() * 0.5 - G2);
                let center = egui::Pos2::new(r.center().x, r.center().y);
                // Direct fraction, no easing animation: egui value
                // animation repaints at display rate, and four gauges
                // easing after every sample was a main idle-CPU cost.
                let animated = g.fraction;
                theme::paint_gauge_arc_state(
                    ui.painter(),
                    center,
                    radius,
                    &p,
                    animated,
                    g.color,
                    g.designed_idle,
                );
                // Value optically centred in the arc opening, sized to
                // fit the inner chord instead of a length guess.
                let vbase = 28.0;
                let vw = theme::text_width(ui, &g.value, theme::font_id(F::Sb, vbase));
                let vsize = (vbase * ((radius * 1.55) / vw.max(1.0)).min(1.0)).max(17.0);
                theme::paint_centered(
                    ui.painter(),
                    egui::Pos2::new(center.x, center.y - 4.0),
                    &g.value,
                    theme::font_id(F::Sb, vsize),
                    p.text,
                );
                theme::paint_centered(
                    ui.painter(),
                    egui::Pos2::new(r.center().x, r.bottom() - 10.0),
                    &g.sub,
                    theme::font_id(F::Reg, 12.0),
                    p.dim,
                );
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
        let discharge_fresh = now - last_t(&self.discharge_samples) <= 5.0;
        let use_discharge =
            discharge_fresh && last_t(&self.discharge_samples) >= last_t(&self.cpu_load_samples);
        let (title, unit) = if use_discharge {
            ("LIVE DISCHARGE", "W")
        } else {
            ("LIVE CPU LOAD", "%")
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
        let window_max = buffer
            .points
            .iter()
            .filter(|(t, _)| *t >= now - GRAPH_WINDOW_SECS && *t <= now)
            .map(|(_, v)| *v)
            .fold(0.0f32, f32::max);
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
            smooth_series(&graph_points(buffer, now, GRAPH_WINDOW_SECS, axis_hi), 240)
        } else {
            Vec::new()
        };
        let last_value = buffer.last();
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
        #[derive(Clone)]
        enum DisplayRow {
            Row(VerifyRow),
            SkippedHeader(usize),
        }
        let mut display_rows: Vec<DisplayRow> = Vec::new();
        if self.verify_expanded {
            display_rows.extend(applied_rows.iter().cloned().map(DisplayRow::Row));
            if !skipped_rows.is_empty() {
                display_rows.push(DisplayRow::SkippedHeader(skipped_rows.len()));
                display_rows.extend(skipped_rows.iter().cloned().map(DisplayRow::Row));
            }
        } else {
            display_rows.extend(
                applied_rows
                    .iter()
                    .take(theme::TABLE_ROWS_SHOWN)
                    .cloned()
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
            (width - G3) / 2.0
        } else {
            width
        };

        let draw_graph = |ui: &mut egui::Ui, rect: egui::Rect| {
            ui.painter().add(theme::card_shape(rect, &p));
            let inner = rect.shrink(PAD_CARD);
            let painter = ui.painter();
            theme::paint_centered(
                painter,
                egui::Pos2::new(inner.left() + 8.0, inner.top() + 8.0),
                icons::CHART_LINE,
                egui::FontId::new(16.0, egui::FontFamily::Name("Phosphor".into())),
                p.accent_text,
            );
            theme::paint_left_centered(
                painter,
                inner.left() + 22.0,
                inner.top() + 8.0,
                title,
                theme::font_id(F::Sb, 11.5),
                p.dim,
            );
            let now_label = match last_value {
                Some(v) if unit == "%" => format!("Now {v:.1}%"),
                Some(v) if !unit.is_empty() => format!("Now {v:.1} {unit}"),
                _ => "Collecting".to_string(),
            };
            theme::paint_elided(
                painter,
                egui::Rect::from_min_max(
                    egui::Pos2::new(inner.center().x, inner.top()),
                    egui::Pos2::new(inner.right(), inner.top() + 16.0),
                ),
                &now_label,
                theme::font_id(F::Med, 11.5),
                p.faint,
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
                            p.reactor
                        } else {
                            p.reactor_dim
                        },
                    );
                }
                theme::paint_centered(
                    painter,
                    egui::Pos2::new(centre.x, centre.y + 28.0),
                    if real_in_window == 0 {
                        "Collecting live samples from real readings only."
                    } else {
                        "Collecting live samples. The graph draws itself from real readings only."
                    },
                    theme::font_id(F::Reg, 12.0),
                    p.dim,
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
            theme::paint_centered(
                painter,
                egui::Pos2::new(inner.left() + 8.0, inner.top() + 8.0),
                icons::SHIELD_CHECK,
                egui::FontId::new(16.0, egui::FontFamily::Name("Phosphor".into())),
                p.accent_text,
            );
            theme::paint_left_centered(
                painter,
                inner.left() + 22.0,
                inner.top() + 8.0,
                "VERIFIED VALUES",
                theme::font_id(F::Sb, 11.5),
                p.dim,
            );
            // Header badge only when true.
            let badge_text = match &self.last_report {
                Some(r) if r.verify_checked > 0 && r.verify_ok == r.verify_checked => Some((
                    format!("{}/{} PASSED", r.verify_ok, r.verify_checked),
                    p.success,
                )),
                Some(r) if r.verify_checked > 0 => Some((
                    format!("{}/{} PASSED", r.verify_ok, r.verify_checked),
                    p.warning,
                )),
                _ if drift_bad > 0 => Some((format!("{drift_bad} DRIFT"), p.warning)),
                _ => None,
            };
            if let Some((text, color)) = badge_text {
                let font = theme::font_id(F::Sb, 11.0);
                let tw = theme::text_width(ui, &text, font.clone());
                let badge = egui::Rect::from_min_size(
                    egui::Pos2::new(inner.right() - tw - G4, inner.top()),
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
                (inner.left(), inner.width() * 0.44, "PARAMETER"),
                (
                    inner.left() + inner.width() * 0.46,
                    inner.width() * 0.20,
                    "INTENDED",
                ),
                (
                    inner.left() + inner.width() * 0.68,
                    inner.width() * 0.20,
                    "ACTUAL",
                ),
                (
                    inner.left() + inner.width() * 0.90,
                    inner.width() * 0.10,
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
                                egui::vec2(inner.width(), theme::H_TABLE_ROW),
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
                        egui::Pos2::new(cols[0].0 + G1, y),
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
                    egui::FontId::new(16.0, egui::FontFamily::Name("Phosphor".into())),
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
                theme::paint_centered(
                    painter,
                    btn_rect.center(),
                    &toggle_label,
                    theme::font_id(F::Med, 12.5),
                    p.text,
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
            // Graph keeps its own height when the table expands; only
            // the collapsed pair is equal-height.
            draw_graph(
                ui,
                egui::Rect::from_min_size(
                    row_rect.min,
                    egui::vec2(col_w, graph_h.max(row_h.min(H_GRAPH_CARD))),
                ),
            );
            draw_table(
                ui,
                egui::Rect::from_min_size(
                    egui::Pos2::new(row_rect.left() + col_w + G3, row_rect.top()),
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
        let p = self.pal;
        ui.label(theme::rt(
            "Everything the app did, in order. Filter by word or level.",
            F::Reg,
            14.0,
            p.dim,
        ));
        ui.add_space(G3);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
            let edit = egui::TextEdit::singleline(&mut self.log_filter)
                .hint_text("Filter log...")
                .desired_width(260.0)
                .font(theme::font_id(F::Reg, 13.5))
                .margin(egui::Margin::symmetric(G3, G2));
            ui.add(edit);
            // Level filter chips with live counts. Click toggles.
            // Rows + counts cached: filtering lowercases every log line,
            // which must not run per animation frame.
            let cache_key = (
                self.log.len(),
                self.log_filter.clone(),
                self.log_level_filter,
            );
            let cache_hit = self
                .log_rows_cache
                .as_ref()
                .map(|(len, filter, level, _, _)| {
                    *len == cache_key.0 && *filter == cache_key.1 && *level == cache_key.2
                })
                .unwrap_or(false);
            if !cache_hit {
                let filter = self.log_filter.to_ascii_lowercase();
                let mut counts = [0usize; 4];
                let mut rows: Vec<usize> = Vec::new();
                for (i, l) in self.log.iter().enumerate() {
                    counts[match l.level {
                        LogLevel::Info => 0,
                        LogLevel::Ok => 1,
                        LogLevel::Warn => 2,
                        LogLevel::Error => 3,
                    }] += 1;
                    if (filter.is_empty() || l.text.to_ascii_lowercase().contains(&filter))
                        && self.log_level_filter.map(|f| f == l.level).unwrap_or(true)
                    {
                        rows.push(i);
                    }
                }
                self.log_rows_cache = Some((cache_key.0, cache_key.1, cache_key.2, rows, counts));
            }
            let level_counts = self.log_rows_cache.as_ref().unwrap().4;
            let counts = [
                (None, "All", self.log.len(), p.text),
                (Some(LogLevel::Info), "Info", level_counts[0], p.dim),
                (Some(LogLevel::Ok), "OK", level_counts[1], p.success),
                (Some(LogLevel::Warn), "Warn", level_counts[2], p.warning),
                (Some(LogLevel::Error), "Error", level_counts[3], p.danger),
            ];
            for (level, label, count, color) in counts {
                let selected = self.log_level_filter == level;
                let text = format!("{label} · {count}");
                let font = theme::font_id(F::Med, 12.5);
                let tw = theme::text_width(ui, &text, font.clone());
                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(tw + G4 * 2.0, H_CHIP + G1),
                    egui::Sense::click(),
                );
                let painter = ui.painter();
                painter.rect_filled(
                    rect,
                    (H_CHIP + G1) * 0.5,
                    if selected {
                        theme::tint(&p, color)
                    } else {
                        p.raised
                    },
                );
                painter.rect_stroke(
                    rect,
                    (H_CHIP + G1) * 0.5,
                    Stroke::new(
                        if selected { 1.5_f32 } else { 1.0_f32 },
                        if selected {
                            color.gamma_multiply(0.6)
                        } else {
                            p.border
                        },
                    ),
                );
                theme::focus_ring(painter, rect, (H_CHIP + G1) * 0.5, resp.has_focus(), &p);
                theme::paint_centered(
                    painter,
                    rect.center(),
                    &text,
                    font,
                    if selected { color } else { p.dim },
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.log_level_filter = if self.log_level_filter == level && level.is_some() {
                        None
                    } else {
                        level
                    };
                }
            }
            ui.label(theme::rt("Follow", F::Med, 13.5, p.dim));
            theme::switch(ui, &p, "log-follow", &mut self.log_follow, true);
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Secondary,
                Some(icons::COPY),
                "Copy",
                0.0,
                H_CTRL,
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
            if theme::button_icon(
                ui,
                &p,
                BtnKind::Secondary,
                Some(icons::TRASH),
                "Clear",
                0.0,
                H_CTRL,
                true,
            )
            .on_hover_text("Clear the log")
            .clicked()
            {
                self.log.clear();
                self.diag_dirty = true;
            }
        });
        ui.add_space(G3);
        let rows: Vec<usize> = self
            .log_rows_cache
            .as_ref()
            .map(|(_, _, _, rows, _)| rows.clone())
            .unwrap_or_default();
        let avail_h = (ui.available_height() - G2).max(160.0);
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
        if self.log.is_empty() {
            child.label(theme::rt("Log is empty.", F::Reg, 14.0, p.faint));
            return;
        }
        if rows.is_empty() {
            child.label(theme::rt(
                "No log line matches the filter.",
                F::Reg,
                14.0,
                p.faint,
            ));
            return;
        }
        // Only visible rows are laid out. Each row: level chip + readable
        // mono text, one line, never wrapped into a wall.
        egui::ScrollArea::both()
            .id_salt("live-log")
            .stick_to_bottom(self.log_follow)
            .show_rows(&mut child, 24.0, rows.len(), |ui, range| {
                for idx in range {
                    let line = &self.log[rows[idx]];
                    let (label, color) = match line.level {
                        LogLevel::Info => ("INFO", p.dim),
                        LogLevel::Ok => ("OK", p.success),
                        LogLevel::Warn => ("WARN", p.warning),
                        LogLevel::Error => ("ERROR", p.danger),
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(G2, 0.0);
                        let (chip, _) =
                            ui.allocate_exact_size(egui::vec2(52.0, 20.0), egui::Sense::hover());
                        ui.painter().rect_filled(chip, 10.0, theme::tint(&p, color));
                        theme::paint_centered(
                            ui.painter(),
                            chip.center(),
                            label,
                            theme::font_id(F::Sb, 10.5),
                            color,
                        );
                        ui.add(
                            egui::Label::new(theme::rt(
                                &line.text,
                                F::Mono,
                                12.5,
                                if line.level == LogLevel::Info {
                                    p.dim
                                } else {
                                    color
                                },
                            ))
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
                }
            });
    }

    fn visible_log_text(&self) -> String {
        let filter = self.log_filter.to_ascii_lowercase();
        self.log
            .iter()
            .filter(|l| {
                (filter.is_empty() || l.text.to_ascii_lowercase().contains(&filter))
                    && self.log_level_filter.map(|f| f == l.level).unwrap_or(true)
            })
            .map(|l| l.text.clone())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

// ---------------------------------------------------------------- settings
impl App {
    fn settings_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        let busy = self.busy;
        if self.settings_dirty() {
            self.diag_dirty = true;
        }
        let width = ui.available_width();
        ui.label(theme::rt(
            "Rules for both modes. Apply saves first, so what you see is what runs.",
            F::Reg,
            14.0,
            p.dim,
        ));
        ui.add_space(G4);

        let display_card = |ui: &mut egui::Ui, cfg: &mut Config, desktop: bool| {
            theme::card(ui, &p, |ui| {
                theme::card_title(
                    ui,
                    &p,
                    icons::MONITOR,
                    "Display",
                    if desktop {
                        "Desktop: brightness is kept, not applied here."
                    } else {
                        "Brightness and refresh per mode."
                    },
                );
                ui.add_space(G2);
                slider_row(
                    ui,
                    &p,
                    "Maximum brightness",
                    "Panel brightness in Maximum.",
                    &mut cfg.maximum_brightness,
                    10..=100,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient brightness",
                    "Panel brightness in Efficient.",
                    &mut cfg.efficient_brightness,
                    10..=100,
                    "%",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Maximum refresh",
                    "0 means display maximum.",
                    &mut cfg.maximum_refresh_hz,
                    0..=480,
                    " Hz",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Efficient refresh",
                    "Lower refresh saves battery.",
                    &mut cfg.efficient_refresh_hz,
                    24..=240,
                    " Hz",
                    !busy,
                );
            });
        };
        let timers_card = |ui: &mut egui::Ui, cfg: &mut Config| {
            theme::card(ui, &p, |ui| {
                theme::card_title(
                    ui,
                    &p,
                    icons::TIMER,
                    "Efficient timers",
                    "Maximum never sleeps. Screen stays on.",
                );
                ui.add_space(G2);
                slider_row(
                    ui,
                    &p,
                    "Sleep after",
                    "Standby timer in Efficient.",
                    &mut cfg.efficient_standby_minutes,
                    1..=240,
                    " min",
                    !busy,
                );
                slider_row(
                    ui,
                    &p,
                    "Screen off after",
                    "Display timer in Efficient.",
                    &mut cfg.efficient_monitor_minutes,
                    1..=120,
                    " min",
                    !busy,
                );
            });
        };
        let policies_card = |ui: &mut egui::Ui, cfg: &mut Config| {
            theme::card(ui, &p, |ui| {
                theme::card_title(
                    ui,
                    &p,
                    icons::SHIELD_CHECK,
                    "Policies",
                    "What else follows the mode.",
                );
                ui.add_space(G2);
                switch_row(
                    ui,
                    &p,
                    "pol-browser",
                    "Browser saver policies",
                    "Tab sleeping and battery saver follow the mode. Restart browsers after switching.",
                    &mut cfg.apply_browser_policies,
                    !busy,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-startup",
                    "Startup apps per mode",
                    "Useful apps run in Maximum, stay off in Efficient. Junk stays off in both.",
                    &mut cfg.apply_startup_apps,
                    !busy,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-gpu",
                    "Per-app GPU preferences",
                    "On hybrid machines, browsers and chat use the integrated GPU in Efficient. Pinned apps prefer the discrete GPU where one exists.",
                    &mut cfg.apply_gpu_preferences,
                    !busy,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-updates",
                    "Check for updates",
                    "Ask GitHub at startup if a newer release exists. Check only: installing always needs your click in About.",
                    &mut cfg.check_updates,
                    !busy,
                );
                switch_row(
                    ui,
                    &p,
                    "pol-vendor",
                    "Vendor guidance",
                    "Exact manual profile and fan steps for your brand. This app calls no other app.",
                    &mut cfg.show_vendor_guidance,
                    !busy,
                );
            });
        };
        let desktop = self
            .hw
            .as_ref()
            .map(|h| !h.machine_kind().is_portable())
            .unwrap_or(false);
        if width >= 980.0 {
            ui.horizontal_top(|ui| {
                let col_w = (width - G3 - G2 * 2.0) / 2.0;
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    display_card(ui, &mut self.cfg, desktop);
                    ui.add_space(G3);
                    timers_card(ui, &mut self.cfg);
                });
                ui.add_space(G3);
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    policies_card(ui, &mut self.cfg);
                    ui.add_space(G3);
                    theme::card(ui, &p, |ui| {
                        theme::card_title(
                            ui,
                            &p,
                            icons::GAUGE,
                            "At a glance",
                            "The values both modes will use.",
                        );
                        ui.add_space(G3);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                            theme::chip_tone(
                                ui,
                                &p,
                                Some(icons::LIGHTNING),
                                &format!(
                                    "Maximum {}% · {}",
                                    self.cfg.maximum_brightness,
                                    if self.cfg.maximum_refresh_hz == 0 {
                                        "display max".to_string()
                                    } else {
                                        format!("{} Hz", self.cfg.maximum_refresh_hz)
                                    }
                                ),
                                p.text,
                            );
                            theme::chip_tone(
                                ui,
                                &p,
                                Some(icons::LEAF),
                                &format!(
                                    "Efficient {}% · {} Hz",
                                    self.cfg.efficient_brightness, self.cfg.efficient_refresh_hz
                                ),
                                p.text,
                            );
                            theme::chip_tone(
                                ui,
                                &p,
                                Some(icons::TIMER),
                                &format!(
                                    "Sleep {} min · screen {} min",
                                    self.cfg.efficient_standby_minutes,
                                    self.cfg.efficient_monitor_minutes
                                ),
                                p.text,
                            );
                            theme::chip_tone(
                                ui,
                                &p,
                                Some(icons::FAN),
                                &self.fan_label(),
                                p.success,
                            );
                        });
                    });
                });
            });
        } else {
            display_card(ui, &mut self.cfg, desktop);
            ui.add_space(G3);
            timers_card(ui, &mut self.cfg);
            ui.add_space(G3);
            policies_card(ui, &mut self.cfg);
        }
        ui.add_space(G4);

        theme::card(ui, &p, |ui| {
            theme::card_title(
                ui,
                &p,
                icons::LIST_BULLETS,
                "App lists",
                "One entry per line. Only entries that already exist are touched.",
            );
            ui.add_space(G3);
            if width >= 1100.0 {
                ui.horizontal_top(|ui| {
                    let col_w = (ui.available_width() - G3 * 2.0) / 3.0;
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        list_editor(
                            ui,
                            &p,
                            "Useful startup apps",
                            "On in Maximum, off in Efficient.",
                            &mut self.useful_text,
                            !busy,
                        );
                    });
                    ui.add_space(G3);
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        list_editor(
                            ui,
                            &p,
                            "Junk startup apps",
                            "Off in both modes.",
                            &mut self.junk_text,
                            !busy,
                        );
                    });
                    ui.add_space(G3);
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        list_editor(
                            ui,
                            &p,
                            "Discrete-GPU pinned apps",
                            "Exe names, preferring the discrete GPU where one exists.",
                            &mut self.gpu_text,
                            !busy,
                        );
                    });
                });
            } else {
                list_editor(
                    ui,
                    &p,
                    "Useful startup apps",
                    "On in Maximum, off in Efficient.",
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
                list_editor(
                    ui,
                    &p,
                    "Discrete-GPU pinned apps",
                    "Exe names, preferring the discrete GPU where one exists.",
                    &mut self.gpu_text,
                    !busy,
                );
            }
        });

        if let Some(hw) = self.hw.clone() {
            if !hw.discovered_apps.is_empty() {
                ui.add_space(G4);
                theme::card(ui, &p, |ui| {
                    theme::card_title(
                        ui,
                        &p,
                        icons::SQUARES_FOUR,
                        "Apps found on this machine",
                        "Browsers and chat go integrated in Efficient. Launchers stay discrete.",
                    );
                    ui.add_space(G3);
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
                        for app in &hw.discovered_apps {
                            theme::chip(ui, &p, None, &app.name);
                        }
                    });
                });
            }
        }

        let warnings = self.cfg.warnings();
        if !warnings.is_empty() {
            ui.add_space(G4);
            theme::card(ui, &p, |ui| {
                theme::card_title(
                    ui,
                    &p,
                    icons::WARNING,
                    "Check these values",
                    "They still apply. They just look like a mistake.",
                );
                ui.add_space(G2);
                for w in &warnings {
                    ui.horizontal(|ui| {
                        ui.label(theme::icon_rt(icons::WARNING, false, 16.0, p.warning));
                        ui.add_space(G1);
                        ui.label(theme::rt(w, F::Med, 13.5, p.warning));
                    });
                    ui.add_space(G1);
                }
            });
        }
        ui.add_space(G4);

        theme::card(ui, &p, |ui| {
            theme::card_title(
                ui,
                &p,
                icons::FOLDER_OPEN,
                "Files",
                if platform::using_fallback_home() {
                    "Plain text config in %LOCALAPPDATA% (folder beside the exe is not writable). Edit by hand any time."
                } else {
                    "Plain text config beside the exe. Edit by hand any time."
                },
            );
            ui.add_space(G3);
            ui.label(theme::rt(
                format!("Config: {}", platform::config_path().display()),
                F::Mono,
                12.5,
                p.dim,
            ));
            ui.add_space(G1);
            ui.label(theme::rt(
                "Out-of-range values are clamped to safe ranges when loaded.",
                F::Reg,
                13.0,
                p.faint,
            ));
            ui.add_space(G3);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::FILE_TEXT),
                    "Open config",
                    0.0,
                    H_CTRL,
                    true,
                )
                .clicked()
                {
                    if let Err(e) = platform::open_path(&platform::config_path()) {
                        self.toast(e, false);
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
                    let dir = platform::config_path()
                        .parent()
                        .map(|d| d.to_path_buf())
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    if let Err(e) = platform::open_path(&dir) {
                        self.toast(e, false);
                    }
                }
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::ARROW_CLOCKWISE),
                    "Reload from file",
                    0.0,
                    H_CTRL,
                    !busy,
                )
                .clicked()
                {
                    if self.settings_dirty() {
                        self.modal = Modal::ReloadSettings;
                    } else {
                        self.reload_settings_from_file();
                    }
                }
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Danger,
                    Some(icons::ARROW_COUNTER_CLOCKWISE),
                    "Reset to defaults",
                    0.0,
                    H_CTRL,
                    !busy,
                )
                .clicked()
                {
                    self.modal = Modal::Reset;
                }
            });
        });

        if self.settings_dirty() {
            ui.add_space(G4);
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 64.0), egui::Sense::hover());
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
            bar.label(theme::icon_rt(icons::PENCIL_SIMPLE, false, 16.0, p.warning));
            bar.add_space(G1);
            bar.label(theme::rt("Unsaved changes", F::Sb, 14.5, p.text));
            bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::button(
                    ui,
                    &p,
                    BtnKind::Primary,
                    "Save settings",
                    0.0,
                    H_CTRL,
                    !busy,
                )
                .clicked()
                {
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
                ui.add_space(G2);
                if theme::button(ui, &p, BtnKind::Secondary, "Revert", 0.0, H_CTRL, !busy).clicked()
                {
                    self.cfg = self.saved_cfg.clone();
                    self.useful_text = list_to_text(&self.cfg.useful_startup_apps);
                    self.junk_text = list_to_text(&self.cfg.junk_startup_apps);
                    self.gpu_text = list_to_text(&self.cfg.high_performance_gpu_apps);
                }
            });
        }
    }
}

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
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 52.0), egui::Sense::hover());
    let label_w = 208.0_f32.min((width - 76.0 - G3 - G2 - 80.0).max(90.0));
    let value_w = 76.0;
    let painter = ui.painter();
    theme::paint_left_centered(
        painter,
        rect.left(),
        rect.top() + 14.0,
        label,
        theme::font_id(F::Med, 14.5),
        if enabled { p.text } else { p.faint },
    );
    theme::paint_elided(
        painter,
        egui::Rect::from_min_size(
            egui::Pos2::new(rect.left(), rect.top() + 28.0),
            egui::vec2(label_w, 18.0),
        ),
        help,
        theme::font_id(F::Reg, 12.0),
        p.faint,
        false,
    );
    let slider_rect = egui::Rect::from_min_max(
        egui::Pos2::new(rect.left() + label_w + G3, rect.top() + 12.0),
        egui::Pos2::new(rect.right() - value_w - G2, rect.bottom() - 12.0),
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
            egui::Pos2::new(rect.right() - value_w, rect.top()),
            rect.max,
        ),
        &text,
        theme::font_id(F::Sb, 17.0),
        if enabled { p.text } else { p.faint },
        true,
    );
}

fn switch_row(
    ui: &mut egui::Ui,
    p: &Palette,
    id: &str,
    title: &str,
    desc: &str,
    on: &mut bool,
    enabled: bool,
) {
    let width = ui.available_width();
    let desc_font = theme::font_id(F::Reg, 13.0);
    let text_w = (width - theme::W_SWITCH - G3 * 2.0 - G3).max(120.0);
    let desc_h = theme::wrapped_height(ui, desc, desc_font.clone(), text_w);
    let row_h = (G2 * 2.0 + 20.0 + G1 + desc_h).max(56.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
    let sw_rect = egui::Rect::from_min_size(
        egui::Pos2::new(
            rect.right() - G3 - theme::W_SWITCH,
            rect.center().y - theme::H_SWITCH * 0.5,
        ),
        egui::vec2(theme::W_SWITCH, theme::H_SWITCH),
    );
    let sw = ui.interact(
        sw_rect,
        ui.id().with(id),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if enabled && sw.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool(egui::Id::new(id), *on);
    let painter = ui.painter();
    if sw.hovered() && enabled {
        painter.rect_filled(rect, R_CTRL, p.hover);
    }
    theme::paint_left_centered(
        painter,
        rect.left() + G3,
        rect.top() + G2 + 10.0,
        title,
        theme::font_id(F::Med, 15.0),
        if enabled { p.text } else { p.faint },
    );
    theme::paint_wrapped(
        &painter.with_clip_rect(egui::Rect::from_min_max(
            egui::Pos2::new(rect.left() + G3, rect.top() + G2 + 20.0 + G1),
            egui::Pos2::new(rect.right() - theme::W_SWITCH - G3 * 2.0, rect.bottom()),
        )),
        egui::Rect::from_min_max(
            egui::Pos2::new(rect.left() + G3, rect.top() + G2 + 20.0 + G1),
            egui::Pos2::new(rect.right() - theme::W_SWITCH - G3 * 2.0, rect.bottom()),
        ),
        desc,
        desc_font,
        p.dim,
    );
    theme::paint_switch(painter, sw_rect, p, t, enabled, sw.has_focus());
    if enabled && sw.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.add_space(G1);
}

fn list_editor(
    ui: &mut egui::Ui,
    p: &Palette,
    title: &str,
    desc: &str,
    text: &mut String,
    enabled: bool,
) {
    ui.label(theme::rt(title, F::Med, 14.5, p.text));
    ui.add_space(G1);
    ui.label(theme::rt(desc, F::Reg, 12.5, p.dim));
    ui.add_space(G2);
    ui.add_enabled(
        enabled,
        egui::TextEdit::multiline(text)
            .desired_rows(4)
            .desired_width(ui.available_width())
            .font(theme::font_id(F::Mono, 12.5))
            .margin(egui::Margin::same(G2)),
    );
    ui.add_space(G2);
}

// ---------------------------------------------------------------- diagnostics
impl App {
    fn refresh_diag_cache(&mut self) {
        if !self.diag_dirty {
            return;
        }
        let fallback;
        let hw = match &self.hw {
            Some(hw) => hw,
            None => {
                fallback = Hardware::default();
                &fallback
            }
        };
        self.diag_cache = diagnostic(
            hw,
            &self.cfg,
            self.last_report.as_ref(),
            &self.log,
            &platform::now_string(),
        );
        self.diag_dirty = false;
    }

    fn diagnostics_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal;
        self.refresh_diag_cache();
        ui.label(theme::rt(
            "Summary first. Full plain-text report below for support.",
            F::Reg,
            14.0,
            p.dim,
        ));
        ui.add_space(G3);
        // Summary tiles: machine, current mode, verify, log size.
        let tiles = vec![
            Tile {
                glyph: icons::DESKTOP_TOWER,
                label: "MACHINE",
                value: self
                    .hw
                    .as_ref()
                    .map(|h| short_machine_name(&h.manufacturer, &h.model))
                    .unwrap_or_else(|| "Scanning".into()),
                detail: self
                    .hw
                    .as_ref()
                    .map(|h| h.machine_kind().label().to_string())
                    .unwrap_or_default(),
                warn: None,
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::POWER,
                label: "CURRENT MODE",
                value: self.current.label().into(),
                detail: match &self.last_report {
                    Some(r) if !r.finished_at.is_empty() => {
                        format!("Applied {}", r.finished_at)
                    }
                    _ => "No apply this session".into(),
                },
                warn: None,
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::SHIELD_CHECK,
                label: "VERIFIED",
                value: match &self.last_report {
                    Some(r) if r.verify_checked > 0 => {
                        format!("{}/{}", r.verify_ok, r.verify_checked)
                    }
                    _ => "Not yet".into(),
                },
                detail: match &self.last_report {
                    Some(r) if r.verify_checked > 0 && r.verify_ok == r.verify_checked => {
                        "Every value read back exact".into()
                    }
                    Some(r) if r.verify_checked > 0 => "Some values differ".into(),
                    _ => "Apply a mode to verify".into(),
                },
                warn: None,
                chips: Vec::new(),
            },
            Tile {
                glyph: icons::SCROLL,
                label: "SESSION LOG",
                value: format!("{} lines", self.log.len()),
                detail: format!(
                    "{} warnings · {} errors",
                    self.log
                        .iter()
                        .filter(|l| l.level == LogLevel::Warn)
                        .count(),
                    self.log
                        .iter()
                        .filter(|l| l.level == LogLevel::Error)
                        .count()
                ),
                warn: None,
                chips: Vec::new(),
            },
        ];
        let width = ui.available_width();
        let cols = if width >= 980.0 { 4 } else { 2 };
        mini_tiles(ui, &p, &tiles, cols);
        ui.add_space(G3);
        // Self-diagnosis: proven problems first, with evidence and the
        // next step. Clean machine = one honest line.
        if self.hw.is_some() {
            let stale = self
                .problems_cache
                .as_ref()
                .map(|(at, _)| at.elapsed() >= Duration::from_secs(2))
                .unwrap_or(true);
            if stale || self.diag_dirty {
                // Clone only on the 2 s recompute, never per frame.
                let problems = match self.hw.clone() {
                    Some(hw_now) => diagnose(
                        &hw_now,
                        &self.cfg,
                        self.last_report.as_ref(),
                        Some(&self.sensors),
                        &self.log,
                    ),
                    None => Vec::new(),
                };
                self.problems_cache = Some((Instant::now(), problems));
            }
            let problems = self
                .problems_cache
                .as_ref()
                .map(|(_, problems)| problems.clone())
                .unwrap_or_default();
            theme::card(ui, &p, |ui| {
                theme::card_title(
                    ui,
                    &p,
                    icons::SHIELD_WARNING,
                    "Problems found",
                    "Self-diagnosis over scan, config, sensors and the last apply.",
                );
                ui.add_space(G2);
                if problems.is_empty() {
                    ui.label(theme::rt(
                        "None. Every checked subsystem reported healthy.",
                        F::Reg,
                        13.5,
                        p.success,
                    ));
                }
                for problem in &problems {
                    let color = match problem.severity {
                        Severity::Error => p.danger,
                        Severity::Warn => p.warning,
                        Severity::Info => p.dim,
                    };
                    ui.horizontal_wrapped(|ui| {
                        theme::chip_tone(ui, &p, None, problem.severity.label(), color);
                        ui.label(theme::rt(
                            format!("{}: {}", problem.area, problem.finding),
                            F::Med,
                            13.5,
                            p.text,
                        ));
                    });
                    ui.label(theme::rt(
                        format!("Evidence: {}", problem.evidence),
                        F::Reg,
                        12.5,
                        p.dim,
                    ));
                    ui.label(theme::rt(
                        format!("Next step: {}", problem.fix),
                        F::Reg,
                        12.5,
                        p.dim,
                    ));
                    ui.add_space(G2);
                }
            });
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
        });
        ui.add_space(G3);
        let avail_h = (ui.available_height() - G2).max(160.0);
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
        egui::ScrollArea::vertical()
            .id_salt("diagnostic-scroll")
            .show(&mut child, |ui| {
                ui.add(
                    egui::Label::new(theme::rt(&self.diag_cache, F::Mono, 12.5, p.dim))
                        .wrap_mode(egui::TextWrapMode::Wrap),
                );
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

        // Updates card: check-only at startup, install on click only.
        theme::card(ui, &p, |ui| {
            theme::card_title(
                ui,
                &p,
                icons::ARROW_CIRCLE_UP,
                "Updates",
                "From GitHub releases. Nothing installs without your click.",
            );
            ui.add_space(G3);
            ui.label(theme::rt(
                if self.update_status.is_empty() {
                    format!("You are on version {APP_VERSION}.")
                } else {
                    self.update_status.clone()
                },
                F::Reg,
                14.0,
                p.dim,
            ));
            if let Some(release) = &self.update_release {
                if !release.notes.is_empty() {
                    ui.add_space(G2);
                    ui.label(theme::rt(release.notes.clone(), F::Reg, 13.0, p.faint));
                }
            }
            ui.add_space(G3);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(G2, G2);
                let checking = self.update_rx.is_some();
                if theme::button_icon(
                    ui,
                    &p,
                    BtnKind::Secondary,
                    Some(icons::ARROWS_CLOCKWISE),
                    if checking {
                        "Checking..."
                    } else {
                        "Check for updates"
                    },
                    0.0,
                    H_CTRL,
                    !checking && !self.update_installing,
                )
                .clicked()
                {
                    self.check_updates(true);
                }
                if self.update_release.is_some() {
                    let label = if self.update_installing {
                        "Downloading...".to_string()
                    } else {
                        format!(
                            "Update to {}",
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
                        !self.update_installing && !self.busy,
                    )
                    .clicked()
                    {
                        self.install_update();
                    }
                }
            });
        });
        ui.add_space(G4);

        let mode_card = |ui: &mut egui::Ui, glyph: &str, title: &str, sub: &str, lines: &[&str]| {
            theme::card(ui, &p, |ui| {
                theme::card_title(ui, &p, glyph, title, sub);
                ui.add_space(G3);
                for line in lines {
                    ui.horizontal(|ui| {
                        ui.label(theme::icon_rt(icons::CHECK, false, 16.0, p.success));
                        ui.add_space(G1);
                        ui.label(theme::rt(*line, F::Reg, 14.0, p.dim));
                    });
                    ui.add_space(G2);
                }
            });
        };
        let max_lines = [
            "Full CPU boost, no core parking",
            "Panel refresh rate, up to its maximum",
            "Background apps on, startup apps as listed",
            "Fans follow temperature, never max",
        ];
        let eff_lines = [
            "Boost off, idle cores park",
            "Lower refresh and brightness",
            "Background apps off, browser savers on",
            "Discrete GPU left to sleep where hybrid",
        ];
        if width >= 980.0 {
            ui.horizontal_top(|ui| {
                let col_w = (width - G3 - G2 * 2.0) / 2.0;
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
                "Discrete GPU is never polled awake on a portable.",
                (if platform::using_fallback_home() {
                    "Settings are plain text in %LOCALAPPDATA%. No accounts."
                } else {
                    "Settings are plain text beside the exe. No accounts."
                }),
            ];
            if width >= 980.0 {
                ui.horizontal_top(|ui| {
                    let col_w = (ui.available_width() - G3 - G2 * 2.0) / 2.0;
                    for chunk in rules.chunks(3) {
                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            for line in chunk {
                                ui.horizontal(|ui| {
                                    ui.label(theme::icon_rt(icons::CHECK, false, 16.0, p.success));
                                    ui.add_space(G1);
                                    ui.label(theme::rt(*line, F::Reg, 14.0, p.dim));
                                });
                                ui.add_space(G2);
                            }
                        });
                        ui.add_space(G3);
                    }
                });
            } else {
                for line in rules {
                    ui.horizontal(|ui| {
                        ui.label(theme::icon_rt(icons::CHECK, false, 16.0, p.success));
                        ui.add_space(G1);
                        ui.label(theme::rt(line, F::Reg, 14.0, p.dim));
                    });
                    ui.add_space(G2);
                }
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
    // Window icon: raw RGBA decoded from the app icon at build-prep time,
    // embedded so no image decoder is needed at runtime.
    let icon = std::sync::Arc::new(egui::IconData {
        rgba: include_bytes!("../assets/icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    });
    // Real transparency: ask for an alpha-capable window and a backdrop
    // material. If the platform cannot provide it, the app still runs and
    // falls back to opaque surfaces (see `glass` below).
    let glass_requested = platform::glass_supported();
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
            .with_transparent(glass_requested),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            let hwnd = window_handle_of(cc);
            let (glass, hwnd) = platform::init_window(glass_requested, hwnd);
            Ok(Box::new(App::new(
                cc.egui_ctx.clone(),
                already_running,
                glass,
                hwnd,
            )))
        }),
    )
}
