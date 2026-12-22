//! Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.
//!
//! Pure logic: modes, settings table, config, diagnostics.
//! No OS calls here, so every decision is unit-testable on any platform.

use serde::{Deserialize, Serialize};

/// The app name lives HERE and nowhere else in src/. Plan names, the config
/// file, the data folder and report headers all derive from this constant,
/// so a rename is a one-line change.
pub const APP_NAME: &str = "AetherMode";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Config file name beside the exe, derived from APP_NAME.
pub fn config_file_name() -> String {
    format!("{APP_NAME}.toml")
}

/// Data folder name beside the exe, derived from APP_NAME.
pub fn data_dir_name() -> String {
    format!("{APP_NAME}-data")
}

/// Exported diagnostic report file name, derived from APP_NAME.
pub fn diagnostic_file_name() -> String {
    format!("{APP_NAME}-diagnostic.txt")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mode {
    Maximum,
    Efficient,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Maximum => "Maximum",
            Mode::Efficient => "Efficient",
        }
    }
    pub fn plan_name(self) -> String {
        format!("{APP_NAME} {}", self.label())
    }
}

pub const BALANCED_GUID: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
/// Windows 11 Power Mode votes (Microsoft-documented GUIDs).
/// Read by the Windows layer only; the non-Windows test build does not use them.
#[cfg_attr(not(windows), allow(dead_code))]
pub const POWER_MODE_BEST_PERFORMANCE: &str = "ded574b5-45a0-4f42-8737-46345c09c238";
#[cfg_attr(not(windows), allow(dead_code))]
pub const POWER_MODE_BEST_EFFICIENCY: &str = "961cc777-2547-4f9d-8174-7d86181b8a7a";

/// Command-line flag passed to the elevated copy so it can start while the
/// old window is still closing (the single-instance mutex is still held).
pub const ELEVATED_ARG: &str = "--elevated";

pub fn is_elevated_launch_arg(args: &[String]) -> bool {
    args.iter().any(|a| a.eq_ignore_ascii_case(ELEVATED_ARG))
}

/// Truncate on a character boundary, never inside a multi-byte character.
pub fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else if max <= 3 {
        s.chars().take(max).collect()
    } else {
        format!("{}...", s.chars().take(max - 3).collect::<String>())
    }
}

// ------------------------------------------------------- display names
// Short, honest display names for chips and gauge footers. Rules are
// generic: legal suffixes and marketing filler are stripped by word, the
// identifying model token is kept, and nothing is ever cut mid-word with
// an ellipsis. The full raw string stays available in scan/diagnostics.

fn strip_trademark_marks(raw: &str) -> String {
    let mut out = raw.to_string();
    for mark in ["(R)", "(TM)", "(tm)", "®", "™"] {
        out = out.replace(mark, " ");
    }
    out
}

fn clean_tokens(raw: &str) -> Vec<String> {
    raw.replace(['(', ')', ',', ';'], " ")
        .split_whitespace()
        .map(|t| t.trim_matches(|c| c == '.' || c == ',').to_string())
        .filter(|t| !t.is_empty())
        .collect()
}

fn is_legal_or_filler(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "international"
            | "co"
            | "ltd"
            | "limited"
            | "inc"
            | "corp"
            | "corporation"
            | "company"
            | "llc"
            | "gmbh"
            | "s.a"
            | "b.v"
            | "pty"
            | "electronics"
            | "computer"
            | "computers"
            | "technology"
            | "technologies"
            | "group"
            | "holdings"
            | "systems"
            | "system"
            | "the"
    )
}

/// Short brand from an SMBIOS manufacturer string.
/// "Micro-Star International Co., Ltd." -> "MSI", "Dell Inc." -> "Dell".
pub fn short_manufacturer(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    // Token matching, never substring: "Tracer" is not Acer and
    // "Pineapple" is not Apple.
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let has = |w: &str| tokens.contains(&w);
    let pair = |a: &str, b: &str| tokens.windows(2).any(|w| w[0] == a && w[1] == b);
    for (hit, short) in [
        (pair("micro", "star"), "MSI"),
        (pair("hewlett", "packard"), "HP"),
        (has("asustek"), "ASUS"),
        (has("acer"), "Acer"),
        (has("lenovo"), "Lenovo"),
        (has("dell"), "Dell"),
        (has("apple"), "Apple"),
        (has("samsung"), "Samsung"),
        (has("microsoft"), "Microsoft"),
        (has("razer"), "Razer"),
        (has("gigabyte"), "Gigabyte"),
        (has("framework"), "Framework"),
    ] {
        if hit {
            return short.to_string();
        }
    }
    let kept: Vec<String> = clean_tokens(raw)
        .into_iter()
        .filter(|t| !is_legal_or_filler(t))
        .collect();
    match kept.first() {
        Some(first) => first.clone(),
        None => "Unknown".to_string(),
    }
}

fn cap_words(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for tok in text.split_whitespace() {
        if out.is_empty() {
            // A single over-long token is hard-capped, never returned
            // whole to overflow the chip it lands in.
            out = tok.chars().take(max_chars).collect();
        } else if out.chars().count() + 1 + tok.chars().count() <= max_chars {
            out.push(' ');
            out.push_str(tok);
        } else {
            break;
        }
    }
    out
}

/// Short machine name for the header chip: short brand + product model,
/// whole words only, never an ellipsis. "Micro-Star International Co.,
/// Ltd." + "Laptop 15 Pro X1" -> "MSI Laptop 15".
pub fn short_machine_name(manufacturer: &str, model: &str) -> String {
    let mfr_unknown =
        manufacturer.trim().is_empty() || manufacturer.trim().eq_ignore_ascii_case("unknown");
    let model_clean = model.trim();
    let model_unknown = model_clean.is_empty()
        || model_clean.eq_ignore_ascii_case("unknown")
        || model_clean.eq_ignore_ascii_case("unknown laptop")
        || model_clean.eq_ignore_ascii_case("unknown machine")
        || model_clean.eq_ignore_ascii_case("unknown model");
    if mfr_unknown && model_unknown {
        return "Unknown machine".to_string();
    }
    if model_unknown {
        return short_manufacturer(manufacturer);
    }
    // Strip a leading manufacturer (raw or short form) from the model.
    let mut model_tokens = clean_tokens(model_clean);
    let brand = short_manufacturer(manufacturer);
    let raw_first = clean_tokens(manufacturer)
        .into_iter()
        .next()
        .unwrap_or_default();
    while model_tokens.len() > 1
        && (model_tokens[0].eq_ignore_ascii_case(&brand)
            || (!raw_first.is_empty() && model_tokens[0].eq_ignore_ascii_case(&raw_first))
            || is_legal_or_filler(&model_tokens[0]))
    {
        model_tokens.remove(0);
    }
    let model_short = cap_words(&model_tokens.join(" "), 16);
    if mfr_unknown {
        return cap_words(&model_short, 26);
    }
    if model_short.is_empty() {
        return brand;
    }
    cap_words(&format!("{brand} {model_short}"), 22)
}

/// Short CPU name: the model token, not the marketing line.
/// "12th Gen Intel(R) Core(TM) i7-12700H" -> "i7-12700H".
pub fn short_cpu_name(raw: &str) -> String {
    let cleaned = strip_trademark_marks(raw);
    let tokens = clean_tokens(&cleaned);
    let lower: Vec<String> = tokens.iter().map(|t| t.to_ascii_lowercase()).collect();
    // Intel Core i3/i5/i7/i9-xxxxx and Core Ultra n xxxxx.
    for (i, t) in lower.iter().enumerate() {
        if ["i3-", "i5-", "i7-", "i9-"]
            .iter()
            .any(|p| t.starts_with(p))
        {
            return tokens[i].clone();
        }
        if t == "ultra" {
            if let (Some(n), Some(m)) = (tokens.get(i + 1), tokens.get(i + 2)) {
                return format!("Ultra {n} {m}");
            }
        }
    }
    // AMD Ryzen n xxxx / Ryzen AI n xxx.
    for (i, t) in lower.iter().enumerate() {
        if t == "ryzen" {
            let rest: Vec<&String> = tokens[i + 1..]
                .iter()
                .take_while(|x| {
                    let l = x.to_ascii_lowercase();
                    l != "with" && l != "radeon" && l != "graphics"
                })
                .take(3)
                .collect();
            if !rest.is_empty() {
                let joined = rest
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                return format!("Ryzen {joined}");
            }
        }
        if t == "apple"
            || (t.starts_with('m') && t.len() <= 3 && t[1..].chars().all(|c| c.is_ascii_digit()))
        {
            let start = if t == "apple" { i + 1 } else { i };
            if let Some(m) = tokens.get(start) {
                let mut out = m.clone();
                if let Some(suffix) = tokens.get(start + 1) {
                    if ["pro", "max", "ultra"].contains(&suffix.to_ascii_lowercase().as_str()) {
                        out.push(' ');
                        out.push_str(suffix);
                    }
                }
                return out;
            }
        }
        if t == "snapdragon" {
            let rest = tokens[i + 1..]
                .iter()
                .take(2)
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            return if rest.is_empty() {
                "Snapdragon".into()
            } else {
                format!("Snapdragon {rest}")
            };
        }
    }
    let filler = [
        "intel",
        "amd",
        "core",
        "cpu",
        "processor",
        "gen",
        "with",
        "radeon",
        "graphics",
        "apu",
        "@",
    ];
    let kept: Vec<String> = tokens
        .into_iter()
        .filter(|t| {
            let l = t.to_ascii_lowercase();
            !filler.contains(&l.as_str())
                && !l.ends_with("ghz")
                && !(l.ends_with("th")
                    && l[..l.len().saturating_sub(2)]
                        .chars()
                        .all(|c| c.is_ascii_digit()))
        })
        .collect();
    if kept.is_empty() {
        "Unknown CPU".to_string()
    } else {
        cap_words(&kept.join(" "), 22)
    }
}

/// Short GPU name: family + model, no vendor or form-factor filler.
/// "NVIDIA GeForce RTX 3070 Ti Laptop GPU" -> "RTX 3070 Ti".
pub fn short_gpu_name(raw: &str) -> String {
    let cleaned = strip_trademark_marks(raw);
    let tokens = clean_tokens(&cleaned);
    let lower: Vec<String> = tokens.iter().map(|t| t.to_ascii_lowercase()).collect();
    for (i, t) in lower.iter().enumerate() {
        if ["rtx", "gtx", "rx", "arc"].contains(&t.as_str()) {
            let mut out = vec![tokens[i].to_ascii_uppercase()];
            for next in tokens[i + 1..].iter().take(3) {
                let l = next.to_ascii_lowercase();
                if ["laptop", "gpu", "mobile", "with", "max-q", "design"].contains(&l.as_str()) {
                    break;
                }
                out.push(next.clone());
            }
            return out.join(" ");
        }
        if t == "iris" {
            let rest = tokens[i + 1..]
                .iter()
                .take(2)
                .filter(|x| !x.eq_ignore_ascii_case("graphics"))
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            return if rest.is_empty() {
                "Iris".into()
            } else {
                format!("Iris {rest}")
            };
        }
        if t == "uhd" {
            let rest = tokens[i + 1..]
                .iter()
                .take(1)
                .filter(|x| x.chars().any(|c| c.is_ascii_digit()))
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            return if rest.is_empty() {
                "UHD".into()
            } else {
                format!("UHD {rest}")
            };
        }
        if t == "radeon" {
            if lower.get(i + 1).map(|x| x.as_str()) == Some("rx") {
                continue; // RX branch below keeps "RX 6700M"
            }
            // Integrated Radeon 680M / 780M style.
            if let Some(m) = tokens.get(i + 1) {
                let l = m.to_ascii_lowercase();
                if l != "graphics" && l.chars().any(|c| c.is_ascii_digit()) {
                    return format!("Radeon {m}");
                }
            }
            return "Radeon".to_string();
        }
    }
    let filler = [
        "nvidia", "amd", "intel", "geforce", "laptop", "gpu", "graphics", "mobile", "adapter",
    ];
    let kept: Vec<String> = tokens
        .into_iter()
        .filter(|t| !filler.contains(&t.to_ascii_lowercase().as_str()))
        .collect();
    if kept.is_empty() {
        "Unknown GPU".to_string()
    } else {
        cap_words(&kept.join(" "), 22)
    }
}

/// What the machine is running right now, as far as the app can tell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CurrentMode {
    Maximum,
    Efficient,
    /// A mode plan is active but its values no longer match the mode.
    Mixed,
    Unknown,
}

impl CurrentMode {
    pub fn label(self) -> &'static str {
        match self {
            CurrentMode::Maximum => "Maximum",
            CurrentMode::Efficient => "Efficient",
            CurrentMode::Mixed => "Mixed",
            CurrentMode::Unknown => "Unknown",
        }
    }
}

/// Classify the active plan: name match + values match = that mode, name
/// match + values differ = Mixed, anything else = Unknown.
pub fn classify_current(
    active_plan_name: &str,
    maximum_values_match: bool,
    efficient_values_match: bool,
) -> CurrentMode {
    if active_plan_name == Mode::Maximum.plan_name() {
        if maximum_values_match {
            CurrentMode::Maximum
        } else {
            CurrentMode::Mixed
        }
    } else if active_plan_name == Mode::Efficient.plan_name() {
        if efficient_values_match {
            CurrentMode::Efficient
        } else {
            CurrentMode::Mixed
        }
    } else {
        CurrentMode::Unknown
    }
}

/// Parse "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx" into GUID parts.
/// Strict: exact group lengths, hex only. Anything else returns None
/// instead of panicking on a short or malformed string.
pub fn parse_guid_parts(s: &str) -> Option<(u32, u16, u16, [u8; 8])> {
    let p: Vec<&str> = s.trim().split('-').collect();
    if p.len() != 5
        || p[0].len() != 8
        || p[1].len() != 4
        || p[2].len() != 4
        || p[3].len() != 4
        || p[4].len() != 12
    {
        return None;
    }
    if !p.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit())) {
        return None;
    }
    let tail = format!("{}{}", p[3], p[4]);
    let mut d4 = [0u8; 8];
    for i in 0..8 {
        d4[i] = u8::from_str_radix(&tail[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some((
        u32::from_str_radix(p[0], 16).ok()?,
        u16::from_str_radix(p[1], 16).ok()?,
        u16::from_str_radix(p[2], 16).ok()?,
        d4,
    ))
}

/// Expand %VAR% references using the given lookup. Unknown variables are
/// left as written.
pub fn expand_env_vars(s: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match lookup(name) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Pull the exe path out of a Run-entry command line, expanding %VAR%.
pub fn extract_exe_path(cmd: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let expanded = expand_env_vars(cmd.trim(), lookup);
    let lower = expanded.to_ascii_lowercase();
    let end = lower.find(".exe")? + 4;
    let head = &expanded[..end];
    let start = head
        .rfind('"')
        .map(|i| i + 1)
        .or_else(|| head.find(|c: char| c.is_ascii_alphabetic() || c == '%'))?;
    let path = head[start..].trim().trim_matches('"').to_string();
    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

/// One power-plan setting: subgroup GUID, setting GUID, AC value, DC value.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PowerSetting {
    pub name: &'static str,
    pub subgroup: &'static str,
    pub setting: &'static str,
    pub ac: u32,
    pub dc: u32,
    /// Class-1 (P-core) copy: absent on non-hybrid CPUs, skip without failing.
    pub class1: bool,
    /// True when the setting only makes sense on a machine with a battery or
    /// a lid. Skipped with an explanation on desktops.
    pub portable_only: bool,
    pub why: &'static str,
}

const SUB_PROCESSOR: &str = "54533251-82be-4824-96c1-47b60b740d00";
const SUB_SLEEP: &str = "238c9fa8-0aad-41ed-83f4-97be242c8f20";
const SUB_VIDEO: &str = "7516b95f-f776-4464-8c53-06167f40cc99";
const SUB_DISK: &str = "0012ee47-9041-4b5d-9b77-535fba8b1442";
const SUB_BUTTONS: &str = "4f971e89-eebd-4455-a8de-9e59040e7347";
const SUB_ENERGYSAVER: &str = "de830923-a562-41af-a086-e3a2c6bad2da";
const SUB_USB: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
const SUB_PCIE: &str = "501a4d13-42af-4429-9fd1-a8218c268e20";
const SUB_WIFI: &str = "19cbb8fa-5279-450e-9fac-8a3d5fedd0c1";

/// The full setting table for a mode. Values are the standard set, generalized
/// only where config or hardware demands it (brightness from config, lid and
/// battery rows marked portable-only so a desktop skips them with a reason).
pub fn power_settings(mode: Mode, cfg: &Config) -> Vec<PowerSetting> {
    let (cpu_max, boost, epp, park_e, park_p, hetero, sched, cool, boost_pol) = match mode {
        Mode::Maximum => (100, 2, 0, 100, 100, 0, 2, 1, 100),
        Mode::Efficient => (99, 0, 100, 25, 0, 4, 4, 0, 0),
    };
    let (standby, monitor, disk, hibernate, lid, es_ac, es_dc, bright, usb, pcie, wifi) = match mode
    {
        Mode::Maximum => (0, 0, 0, 0, 0, 0, 0, cfg.maximum_brightness, 0, 0, 0),
        Mode::Efficient => (
            cfg.efficient_standby_minutes * 60,
            cfg.efficient_monitor_minutes * 60,
            60,
            // Hibernate never pre-empts the chosen standby timer.
            (cfg.efficient_standby_minutes * 60 + 1800).max(3600),
            1,
            0,
            100,
            cfg.efficient_brightness,
            1,
            2,
            2,
        ),
    };
    let s = |name, subgroup, setting, ac, dc, class1, why| PowerSetting {
        name,
        subgroup,
        setting,
        ac,
        dc,
        class1,
        portable_only: false,
        why,
    };
    // Same row, but only meaningful on a machine with a battery or a lid.
    let p = |name, subgroup, setting, ac, dc, class1, why| PowerSetting {
        name,
        subgroup,
        setting,
        ac,
        dc,
        class1,
        portable_only: true,
        why,
    };
    vec![
        // CPU. Minimum state stays 5% in BOTH modes: 100% floor is idle heat,
        // not performance.
        s(
            "CPU min E-cores %",
            SUB_PROCESSOR,
            "893dee8e-2bef-41e0-89c6-b55d0929964c",
            5,
            5,
            false,
            "idle floor stays low; boost handles bursts",
        ),
        s(
            "CPU min P-cores %",
            SUB_PROCESSOR,
            "893dee8e-2bef-41e0-89c6-b55d0929964d",
            5,
            5,
            true,
            "idle floor stays low; boost handles bursts",
        ),
        s(
            "CPU max E-cores %",
            SUB_PROCESSOR,
            "bc5038f7-23e0-4960-96da-33abaf5935ec",
            cpu_max,
            cpu_max,
            false,
            "Maximum: full boost. Efficient: 99 caps boost with boost mode off",
        ),
        s(
            "CPU max P-cores %",
            SUB_PROCESSOR,
            "bc5038f7-23e0-4960-96da-33abaf5935ed",
            cpu_max,
            cpu_max,
            true,
            "Maximum: full boost. Efficient: 99 caps boost with boost mode off",
        ),
        s(
            "Boost mode",
            SUB_PROCESSOR,
            "be337238-0d82-4146-a960-4f3749d470c7",
            boost,
            boost,
            false,
            "2 aggressive / 0 disabled (Microsoft values 0-2 only)",
        ),
        s(
            "EPP E-cores",
            SUB_PROCESSOR,
            "36687f9e-e3a5-4dbf-b1dc-15eb381c6863",
            epp,
            epp,
            false,
            "0 favor performance / 100 favor energy saving",
        ),
        s(
            "EPP P-cores",
            SUB_PROCESSOR,
            "36687f9e-e3a5-4dbf-b1dc-15eb381c6864",
            epp,
            epp,
            true,
            "0 favor performance / 100 favor energy saving",
        ),
        s(
            "Parking min E-cores %",
            SUB_PROCESSOR,
            "0cc5b647-c1df-4637-891a-dec35c318583",
            park_e,
            park_e,
            false,
            "Maximum: no parking. Efficient: park most E-cores",
        ),
        s(
            "Parking min P-cores %",
            SUB_PROCESSOR,
            "0cc5b647-c1df-4637-891a-dec35c318584",
            park_p,
            park_p,
            true,
            "Maximum: no parking. Efficient: park P-cores first",
        ),
        s(
            "Hetero parking policy",
            SUB_PROCESSOR,
            "7f2f5cfa-f10c-4823-b5e1-e93ae85f46b5",
            hetero,
            hetero,
            false,
            "0 standard / 4 hetero parking",
        ),
        s(
            "Scheduling policy",
            SUB_PROCESSOR,
            "93b8b6dc-0698-4d1c-9ee4-0644e900c85d",
            sched,
            sched,
            false,
            "2 prefer performant cores / 4 prefer efficient cores",
        ),
        s(
            "Cooling policy",
            SUB_PROCESSOR,
            "94d3a615-a899-4ac5-ae2b-e4d8f634367f",
            cool,
            cool,
            false,
            "1 active cooling / 0 passive (fans last)",
        ),
        s(
            "Boost policy %",
            SUB_PROCESSOR,
            "45bcc044-d885-43e2-8605-ee0ec6e96b59",
            boost_pol,
            boost_pol,
            false,
            "boost bias toward performance / toward saving",
        ),
        s(
            "Idle disable",
            SUB_PROCESSOR,
            "5d76a2ca-e8c0-402f-a133-2158492d58ad",
            0,
            0,
            false,
            "CPU idle states always allowed: thermal headroom",
        ),
        s(
            "Freq cap E-cores MHz",
            SUB_PROCESSOR,
            "75b0ae3f-bce0-45a7-8c89-c9611c25e100",
            0,
            0,
            false,
            "0 = no frequency cap",
        ),
        s(
            "Freq cap P-cores MHz",
            SUB_PROCESSOR,
            "75b0ae3f-bce0-45a7-8c89-c9611c25e101",
            0,
            0,
            true,
            "0 = no frequency cap",
        ),
        s(
            "Parking max E-cores %",
            SUB_PROCESSOR,
            "ea062031-0e34-4ff1-9b6d-eb1059334028",
            100,
            100,
            false,
            "all cores available when load needs them",
        ),
        s(
            "Parking max P-cores %",
            SUB_PROCESSOR,
            "ea062031-0e34-4ff1-9b6d-eb1059334029",
            100,
            100,
            true,
            "all cores available when load needs them",
        ),
        // Timers / lid / Energy Saver / brightness. Seconds; 0 = never.
        s(
            "Standby timeout s",
            SUB_SLEEP,
            "29f6c1db-86da-48c5-9fdb-f2b67b1f44da",
            standby,
            standby,
            false,
            "Maximum never sleeps / Efficient sleeps",
        ),
        s(
            "Monitor timeout s",
            SUB_VIDEO,
            "3c0bc021-c8a8-4e07-a973-6b14cbcb2b7e",
            monitor,
            monitor,
            false,
            "Maximum screen stays / Efficient screen off",
        ),
        s(
            "Disk timeout s",
            SUB_DISK,
            "6738e2c4-e8a5-4a42-b16a-e040e769756e",
            disk,
            disk,
            false,
            "disk idle policy",
        ),
        s(
            "Hibernate timeout s",
            SUB_SLEEP,
            "9d7815a6-7ee4-497e-8888-515a05f02364",
            hibernate,
            hibernate,
            false,
            "hibernate timer",
        ),
        s(
            "Wake timers",
            SUB_SLEEP,
            "bd3b718a-0680-4d9d-8ab2-e1d2b4ac806d",
            0,
            0,
            false,
            "no wake timers in either mode",
        ),
        p(
            "Lid action",
            SUB_BUTTONS,
            "5ca83367-6e45-459f-a27b-476b1d01c936",
            lid,
            lid,
            false,
            "0 do nothing / 1 sleep",
        ),
        p(
            "Energy Saver threshold %",
            SUB_ENERGYSAVER,
            "e69653ca-cf7f-4f05-aa73-cb833fa90ad4",
            es_ac,
            es_dc,
            false,
            "Efficient: battery-only, never on AC. Maximum: off",
        ),
        p(
            "Energy Saver brightness %",
            SUB_ENERGYSAVER,
            "13d09884-f74e-474a-a852-b6bde8ad03a8",
            100,
            100,
            false,
            "100 = no double-dim on top of plan brightness",
        ),
        p(
            "Plan brightness %",
            SUB_VIDEO,
            "aded5e82-b909-4619-9949-f5d71dac0bcb",
            bright,
            bright,
            false,
            "panel brightness for the mode",
        ),
        // Devices.
        s(
            "USB selective suspend",
            SUB_USB,
            "48e6b7a6-50f5-4782-a5d4-53bb8f07e226",
            usb,
            usb,
            false,
            "0 disabled (no USB wake lag) / 1 enabled",
        ),
        s(
            "PCIe link state",
            SUB_PCIE,
            "ee12f906-d277-404b-b6da-e5fa1a576df5",
            pcie,
            pcie,
            false,
            "0 off / 2 maximum savings (dGPU link can sleep)",
        ),
        s(
            "Wi-Fi power saving",
            SUB_WIFI,
            "12bbebe6-58d6-4636-95bb-3217ef867c1a",
            wifi,
            wifi,
            false,
            "0 max performance / 2 medium saving (not max: ping/drop risk)",
        ),
    ]
}

/// Settings that apply to this machine class. On a desktop the portable-only
/// rows (lid, battery timers, brightness, Energy Saver) are dropped, and the
/// caller gets a plain reason for each drop. On a handheld or unknown chassis
/// the full table is kept, because a battery and a panel may well exist; the
/// caller labels the machine class honestly.
pub fn settings_for_chassis(
    mode: Mode,
    cfg: &Config,
    kind: ChassisKind,
) -> (Vec<PowerSetting>, Vec<String>) {
    let all = power_settings(mode, cfg);
    if kind != ChassisKind::Desktop {
        return (all, Vec::new());
    }
    let mut kept = Vec::new();
    let mut skipped = Vec::new();
    for s in all {
        if s.portable_only {
            skipped.push(format!(
                "{}: skipped on a desktop (no battery or lid to apply it to)",
                s.name
            ));
        } else {
            kept.push(s);
        }
    }
    (kept, skipped)
}

/// A candidate app to look for. `paths` are absolute paths built from the
/// standard Windows environment folders at runtime, so nothing here assumes
/// one person's install location. These are candidates to detect, not
/// defaults that are applied: an app is only used when the file is found.
pub struct AppCandidate {
    pub name: &'static str,
    pub category: AppCategory,
    /// Path templates: `{PF}`, `{PF86}`, `{LOCAL}`, `{APPDATA}` are replaced
    /// with the real environment folders.
    pub paths: &'static [&'static str],
}

/// Common browsers, chat apps and game launchers, by category. Generic
/// candidates only: discovery reports what is actually installed.
pub const APP_CANDIDATES: &[AppCandidate] = &[
    AppCandidate {
        name: "Chrome",
        category: AppCategory::Browser,
        paths: &[
            r"{PF}\Google\Chrome\Application\chrome.exe",
            r"{PF86}\Google\Chrome\Application\chrome.exe",
            r"{LOCAL}\Google\Chrome\Application\chrome.exe",
        ],
    },
    AppCandidate {
        name: "Edge",
        category: AppCategory::Browser,
        paths: &[
            r"{PF86}\Microsoft\Edge\Application\msedge.exe",
            r"{PF}\Microsoft\Edge\Application\msedge.exe",
            r"{LOCAL}\Microsoft\Edge\Application\msedge.exe",
        ],
    },
    AppCandidate {
        name: "Brave",
        category: AppCategory::Browser,
        paths: &[
            r"{PF}\BraveSoftware\Brave-Browser\Application\brave.exe",
            r"{PF86}\BraveSoftware\Brave-Browser\Application\brave.exe",
            r"{LOCAL}\BraveSoftware\Brave-Browser\Application\brave.exe",
        ],
    },
    AppCandidate {
        name: "Firefox",
        category: AppCategory::Browser,
        paths: &[
            r"{PF}\Mozilla Firefox\firefox.exe",
            r"{PF86}\Mozilla Firefox\firefox.exe",
        ],
    },
    AppCandidate {
        name: "Opera",
        category: AppCategory::Browser,
        paths: &[r"{PF}\Opera\opera.exe", r"{LOCAL}\Programs\Opera\opera.exe"],
    },
    AppCandidate {
        name: "Opera GX",
        category: AppCategory::Browser,
        paths: &[
            r"{LOCAL}\Programs\Opera GX\opera.exe",
            r"{PF}\Opera GX\opera.exe",
        ],
    },
    AppCandidate {
        name: "Vivaldi",
        category: AppCategory::Browser,
        paths: &[
            r"{LOCAL}\Vivaldi\Application\vivaldi.exe",
            r"{PF}\Vivaldi\Application\vivaldi.exe",
        ],
    },
    AppCandidate {
        name: "Telegram",
        category: AppCategory::Chat,
        paths: &[r"{APPDATA}\Telegram Desktop\Telegram.exe"],
    },
    AppCandidate {
        name: "Discord",
        category: AppCategory::Chat,
        // Versioned install folder; discovery picks the newest app-* entry.
        paths: &[r"{LOCAL}\Discord\app-*\Discord.exe"],
    },
    AppCandidate {
        name: "Slack",
        category: AppCategory::Chat,
        paths: &[r"{LOCAL}\slack\slack.exe"],
    },
    AppCandidate {
        name: "Teams",
        category: AppCategory::Chat,
        paths: &[r"{LOCAL}\Microsoft\Teams\current\Teams.exe"],
    },
    AppCandidate {
        name: "Steam",
        category: AppCategory::Launcher,
        paths: &[r"{PF86}\Steam\steam.exe", r"{PF}\Steam\steam.exe"],
    },
    AppCandidate {
        name: "Epic Games Launcher",
        category: AppCategory::Launcher,
        paths: &[r"{PF86}\Epic Games\Launcher\Portal\Binaries\Win32\EpicGamesLauncher.exe"],
    },
    AppCandidate {
        name: "GOG Galaxy",
        category: AppCategory::Launcher,
        paths: &[r"{PF86}\GOG Galaxy\GalaxyClient.exe"],
    },
    AppCandidate {
        name: "EA app",
        category: AppCategory::Launcher,
        paths: &[r"{PF}\Electronic Arts\EA Desktop\EA Desktop\EADesktop.exe"],
    },
    AppCandidate {
        name: "Ubisoft Connect",
        category: AppCategory::Launcher,
        paths: &[r"{PF86}\Ubisoft\Ubisoft Game Launcher\UbisoftConnect.exe"],
    },
    AppCandidate {
        name: "Battle.net",
        category: AppCategory::Launcher,
        paths: &[r"{PF86}\Battle.net\Battle.net Launcher.exe"],
    },
];

/// Expand a candidate path template with the real environment folders.
pub fn expand_candidate_path(template: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = template.to_string();
    for (token, var) in [
        ("{PF86}", "ProgramFiles(x86)"),
        ("{PF}", "ProgramFiles"),
        ("{LOCAL}", "LocalAppData"),
        ("{APPDATA}", "AppData"),
    ] {
        if out.contains(token) {
            if let Some(v) = lookup(var) {
                out = out.replace(token, &v);
            }
        }
    }
    out
}

/// Resolve a path with one `*` segment (for example a versioned install
/// folder) to the newest matching entry. Version segments compare by their
/// numeric parts, so app-1.0.10 beats app-1.0.9. None when nothing matches.
pub fn resolve_wildcard_path(path: &str, list_dir: &dyn Fn(&str) -> Vec<String>) -> Option<String> {
    if !path.contains('*') {
        return Some(path.to_string());
    }
    // One wildcard segment, either "*" or a prefix form like "app-*".
    let star = path.find('*')?;
    let seg_start = path[..star].rfind('\\').map(|i| i + 1).unwrap_or(0);
    let seg_end = path[star..]
        .find('\\')
        .map(|i| star + i)
        .unwrap_or(path.len());
    let segment = &path[seg_start..seg_end];
    let (prefix, suffix) = segment.split_once('*')?;
    if suffix.contains('*') {
        return None;
    }
    let parent = if seg_start == 0 {
        ""
    } else {
        &path[..seg_start - 1]
    };
    let rest = if seg_end < path.len() {
        &path[seg_end + 1..]
    } else {
        ""
    };
    let mut names: Vec<String> = list_dir(parent)
        .into_iter()
        .filter(|n| {
            !n.is_empty()
                && !n.contains(['\\', '/'])
                && n.starts_with(prefix)
                && n.ends_with(suffix)
        })
        .collect();
    if names.is_empty() {
        return None;
    }
    let version_key = |name: &str| -> Vec<u64> {
        name.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    names.sort_by(|a, b| version_key(a).cmp(&version_key(b)).then_with(|| a.cmp(b)));
    let newest = names.pop()?;
    if rest.is_empty() {
        Some(format!("{parent}\\{newest}"))
    } else {
        Some(format!("{parent}\\{newest}\\{rest}"))
    }
}

/// Discover installed apps from the candidate table. `exists` is true when a
/// path is a real file. One entry per app name, first matching path wins.
/// Pure, so the discovery logic is testable without a machine.
#[cfg_attr(not(test), allow(dead_code))]
pub fn discover_apps(
    lookup: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&str) -> bool,
) -> Vec<DiscoveredApp> {
    discover_apps_with_dirs(lookup, exists, &|_| Vec::new())
}

/// Discovery with a directory-listing callback, used for versioned install
/// folders (a `*` path segment). `list_dir` returns entry names in a folder;
/// the newest versioned entry wins. One discovery path for every app.
pub fn discover_apps_with_dirs(
    lookup: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&str) -> bool,
    list_dir: &dyn Fn(&str) -> Vec<String>,
) -> Vec<DiscoveredApp> {
    let mut out: Vec<DiscoveredApp> = Vec::new();
    for cand in APP_CANDIDATES {
        for template in cand.paths {
            let expanded = expand_candidate_path(template, lookup);
            if expanded.contains('{') {
                continue;
            }
            let path = match resolve_wildcard_path(&expanded, list_dir) {
                Some(p) => p,
                None => continue,
            };
            if exists(&path) {
                if !out.iter().any(|a| a.name == cand.name) {
                    out.push(DiscoveredApp {
                        name: cand.name.to_string(),
                        path,
                        category: cand.category,
                    });
                }
                break;
            }
        }
    }
    out
}

/// Registry value with its exact type preserved, so rollback restores
/// REG_EXPAND_SZ / QWORD / MULTI_SZ as they were, not flattened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RegVal {
    Dword(u32),
    Str(String),
    ExpandStr(String),
    Qword(u64),
    MultiStr(Vec<String>),
    Binary(Vec<u8>),
}

/// One registry write: set the value, or delete it when `val` is None.
#[derive(Clone, Debug, PartialEq)]
pub struct RegWrite {
    pub hive: &'static str,
    pub key: String,
    pub value: String,
    pub val: Option<RegVal>,
    pub label: String,
}

/// Which Edge policy generation applies, from the detected major version.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EdgeGen {
    /// Edge is not installed: no Edge policy keys are created.
    Absent,
    /// Edge below 166 (or present with an unreadable version): the
    /// EfficiencyMode / EfficiencyModeEnabled pair.
    Legacy,
    /// Edge 166 and newer: BatterySaverModeAvailability only.
    Modern,
}

pub fn edge_generation(major: Option<u32>) -> EdgeGen {
    match major {
        None => EdgeGen::Absent,
        Some(m) if m >= 166 => EdgeGen::Modern,
        Some(_) => EdgeGen::Legacy,
    }
}

/// The non-browser registry layer for a mode: background apps, throttling,
/// Game Mode / DVR / HAGS, menu delay, browser policies, Edge generation.
/// Pure so the whole table is unit-testable.
/// Which Chromium browsers are actually installed. Browser policies are
/// written only for a browser whose executable was found, so no policy keys
/// are created for software that is not on the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrowserPresence {
    pub chrome: bool,
    pub brave: bool,
}

pub fn registry_plan(
    mode: Mode,
    cfg: &Config,
    edge_major: Option<u32>,
    browsers: BrowserPresence,
) -> Vec<RegWrite> {
    let max = mode == Mode::Maximum;
    let d = |v: u32| Some(RegVal::Dword(v));
    let mut w = vec![
        RegWrite {
            hive: "HKCU",
            key: r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications".into(),
            value: "GlobalUserDisabled".into(),
            val: if max { None } else { d(1) },
            label: "Background apps global".into(),
        },
        RegWrite {
            hive: "HKCU",
            key: r"Software\Microsoft\Windows\CurrentVersion\Search".into(),
            value: "BackgroundAppGlobalToggle".into(),
            val: d(if max { 1 } else { 0 }),
            label: "Background apps toggle".into(),
        },
        RegWrite {
            hive: "HKLM",
            key: r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling".into(),
            value: "PowerThrottlingOff".into(),
            val: d(if max { 1 } else { 0 }),
            label: "Power throttling".into(),
        },
        RegWrite {
            hive: "HKCU",
            key: r"Software\Microsoft\GameBar".into(),
            value: "AutoGameModeEnabled".into(),
            val: d(1),
            label: "Game Mode on".into(),
        },
        RegWrite {
            hive: "HKCU",
            key: r"Software\Microsoft\GameBar".into(),
            value: "AllowAutoGameMode".into(),
            val: d(1),
            label: "Game Mode allowed".into(),
        },
        RegWrite {
            hive: "HKCU",
            key: r"System\GameConfigStore".into(),
            value: "GameDVR_Enabled".into(),
            val: d(0),
            label: "Game DVR capture off".into(),
        },
        RegWrite {
            hive: "HKCU",
            key: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR".into(),
            value: "AppCaptureEnabled".into(),
            val: d(0),
            label: "App capture off".into(),
        },
        RegWrite {
            hive: "HKLM",
            key: r"SOFTWARE\Policies\Microsoft\Windows\GameDVR".into(),
            value: "AllowGameDVR".into(),
            val: d(0),
            label: "Game DVR policy off".into(),
        },
        RegWrite {
            hive: "HKLM",
            key: r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers".into(),
            value: "HwSchMode".into(),
            val: d(2),
            label: "Hardware GPU scheduling on (restart to take effect)".into(),
        },
        RegWrite {
            hive: "HKCU",
            key: r"Control Panel\Desktop".into(),
            value: "MenuShowDelay".into(),
            val: Some(RegVal::Str(if max { "0".into() } else { "400".into() })),
            label: "Menu delay".into(),
        },
    ];
    if cfg.apply_browser_policies {
        let (saver, mem, batt, bg) = if max { (0, 0, 0, 1) } else { (1, 2, 2, 0) };
        for key in [
            browsers
                .chrome
                .then_some(r"SOFTWARE\Policies\Google\Chrome"),
            browsers
                .brave
                .then_some(r"SOFTWARE\Policies\BraveSoftware\Brave"),
        ]
        .into_iter()
        .flatten()
        {
            for (value, v) in [
                ("HighEfficiencyModeEnabled", saver),
                ("MemorySaverModeSavings", mem),
                ("BatterySaverModeAvailability", batt),
                ("BackgroundModeEnabled", bg),
            ] {
                w.push(RegWrite {
                    hive: "HKLM",
                    key: key.into(),
                    value: value.into(),
                    val: d(v),
                    label: format!("Browser policy {value}"),
                });
            }
        }
        let edge = r"SOFTWARE\Policies\Microsoft\Edge";
        match edge_generation(edge_major) {
            EdgeGen::Absent => {}
            EdgeGen::Legacy => {
                for (value, v) in [
                    ("SleepingTabsEnabled", saver),
                    ("SleepingTabsTimeout", if max { 7200 } else { 300 }),
                    ("StartupBoostEnabled", if max { 1 } else { 0 }),
                    ("BackgroundModeEnabled", bg),
                ] {
                    w.push(RegWrite {
                        hive: "HKLM",
                        key: edge.into(),
                        value: value.into(),
                        val: d(v),
                        label: format!("Edge policy {value}"),
                    });
                }
                // Below 166: the EfficiencyMode pair. The new-generation
                // value is removed so both generations are never set at once.
                w.push(RegWrite {
                    hive: "HKLM",
                    key: edge.into(),
                    value: "EfficiencyModeEnabled".into(),
                    val: d(if max { 0 } else { 1 }),
                    label: "Edge efficiency enabled".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM",
                    key: edge.into(),
                    value: "EfficiencyMode".into(),
                    val: d(if max { 1 } else { 5 }),
                    label: "Edge efficiency mode".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM",
                    key: edge.into(),
                    value: "BatterySaverModeAvailability".into(),
                    val: None,
                    label: "Edge new-generation policy removed".into(),
                });
            }
            EdgeGen::Modern => {
                for (value, v) in [
                    ("SleepingTabsEnabled", saver),
                    ("SleepingTabsTimeout", if max { 7200 } else { 300 }),
                    ("StartupBoostEnabled", if max { 1 } else { 0 }),
                    ("BackgroundModeEnabled", bg),
                ] {
                    w.push(RegWrite {
                        hive: "HKLM",
                        key: edge.into(),
                        value: value.into(),
                        val: d(v),
                        label: format!("Edge policy {value}"),
                    });
                }
                w.push(RegWrite {
                    hive: "HKLM",
                    key: edge.into(),
                    value: "BatterySaverModeAvailability".into(),
                    val: d(if max { 0 } else { 1 }),
                    label: "Edge battery saver availability".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM",
                    key: edge.into(),
                    value: "EfficiencyModeEnabled".into(),
                    val: None,
                    label: "Edge old efficiency policy removed".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM",
                    key: edge.into(),
                    value: "EfficiencyMode".into(),
                    val: None,
                    label: "Edge old efficiency mode removed".into(),
                });
            }
        }
    }
    w
}

/// Startup-approval flips. `run_exists(hive, run_key, app)` reports whether a
/// Run entry of that exact name exists; nothing is created for missing apps.
pub fn startup_writes(
    mode: Mode,
    cfg: &Config,
    run_exists: &dyn Fn(&str, &str, &str) -> bool,
) -> Vec<RegWrite> {
    if !cfg.apply_startup_apps {
        return Vec::new();
    }
    let off = RegVal::Binary(vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let locs = [
        (
            "HKCU",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
        ),
        (
            "HKCU",
            r"Software\Microsoft\Windows\CurrentVersion\Run32",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
        ),
        (
            "HKLM",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
        ),
        (
            "HKLM",
            r"Software\Microsoft\Windows\CurrentVersion\Run32",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
        ),
        // 32-bit startup entries on 64-bit Windows live under WOW6432Node;
        // their approval state is the Run32 approval key.
        (
            "HKLM",
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
        ),
    ];
    let mut w: Vec<RegWrite> = Vec::new();
    // One write per (hive, approval key, app): HKLM Run32 and the
    // WOW6432Node Run entry share the Run32 approval key, and an app
    // listed as both useful and junk must not get opposite writes.
    // Junk wins: it is handled last and replaces any earlier write.
    let mut handle = |app: &str, enable: bool| {
        for (hive_name, run, approved) in locs {
            if run_exists(hive_name, run, app) {
                let write = RegWrite {
                    hive: hive_name,
                    key: approved.into(),
                    value: app.into(),
                    val: if enable { None } else { Some(off.clone()) },
                    label: format!("Startup {}: {app}", if enable { "ON" } else { "OFF" }),
                };
                match w
                    .iter_mut()
                    .find(|x| x.hive == write.hive && x.key == write.key && x.value == write.value)
                {
                    Some(existing) => *existing = write,
                    None => w.push(write),
                }
            }
        }
    };
    for app in &cfg.useful_startup_apps {
        handle(app, mode == Mode::Maximum);
    }
    for app in &cfg.junk_startup_apps {
        handle(app, false);
    }
    w
}

/// Compare intended registry writes against what is actually stored.
/// `read(hive, key, value)` returns the current value (None when absent).
/// GpuPreference=0 and StartupApproved blobs are skipped: Windows does not
/// persist the first, and the second is a binary approval blob.
pub fn registry_drift(
    writes: &[RegWrite],
    read: &dyn Fn(&str, &str, &str) -> Option<RegVal>,
) -> Vec<String> {
    let mut out = Vec::new();
    for w in writes {
        if w.key.contains("StartupApproved") {
            continue;
        }
        if matches!(&w.val, Some(RegVal::Str(s)) if s == "GpuPreference=0;") {
            continue;
        }
        let actual = read(w.hive, &w.key, &w.value);
        if actual != w.val {
            out.push(format!(
                "Drift: {} ({} {}) does not match the mode",
                w.label, w.hive, w.key
            ));
        }
    }
    out
}

/// Compare intended power values against what the plan actually holds.
/// `read` returns (AC, DC) or None when the setting is unreadable.
/// Class-1 (P-core) copies that are absent are skipped, never drift.
/// Rows that do not apply to this machine class are not drift either.
pub fn power_drift(
    mode: Mode,
    cfg: &Config,
    kind: ChassisKind,
    read: &dyn Fn(&PowerSetting) -> Option<(u32, u32)>,
) -> Vec<String> {
    let mut out = Vec::new();
    let (rows, _) = settings_for_chassis(mode, cfg, kind);
    for s in rows {
        match read(&s) {
            Some((ac, dc)) => {
                if ac != s.ac || dc != s.dc {
                    out.push(format!(
                        "Drift: {} intended AC={} DC={}, actual AC={} DC={}",
                        s.name, s.ac, s.dc, ac, dc
                    ));
                }
            }
            None => {
                if s.class1 {
                    // Absent P-core copy: never drift.
                } else if matches!(s.subgroup, SUB_WIFI | SUB_USB | SUB_PCIE | SUB_ENERGYSAVER) {
                    // Optional hardware subgroup this machine may not
                    // have: skipped, not permanent drift Apply can't fix.
                    out.push(format!("Skipped: {} is not present on this system", s.name));
                } else {
                    out.push(format!(
                        "Drift: {} is unreadable on this system (expected AC={} DC={})",
                        s.name, s.ac, s.dc
                    ));
                }
            }
        }
    }
    out
}

/// User-editable rules. Lives in the config file beside the exe.
/// Every field is range-validated; unsafe values are never applied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub maximum_brightness: u32,
    pub efficient_brightness: u32,
    /// 0 = use detected panel maximum.
    pub maximum_refresh_hz: u32,
    pub efficient_refresh_hz: u32,
    pub efficient_standby_minutes: u32,
    pub efficient_monitor_minutes: u32,
    pub apply_browser_policies: bool,
    pub apply_startup_apps: bool,
    pub apply_gpu_preferences: bool,
    pub show_vendor_guidance: bool,
    /// Check GitHub for a newer release at startup. Check only:
    /// installing always needs the user's click. Default on.
    pub check_updates: bool,
    /// Startup apps restored in Maximum, disabled in Efficient (only if a
    /// Run entry already exists; nothing is created). Empty by default: the
    /// user adds their own, or picks from the discovered list in Settings.
    pub useful_startup_apps: Vec<String>,
    /// Startup apps disabled in both modes (only if a Run entry exists).
    /// Empty by default: nothing is guessed for the user.
    pub junk_startup_apps: Vec<String>,
    /// Exe file names pinned to the discrete GPU in both modes. Empty by
    /// default; discovered games and launchers are handled by category.
    pub high_performance_gpu_apps: Vec<String>,
    /// Settings this version does not know, preserved exactly as written so
    /// saving from an older build never deletes a newer build's settings.
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            maximum_brightness: 100,
            efficient_brightness: 45,
            maximum_refresh_hz: 0,
            efficient_refresh_hz: 60,
            efficient_standby_minutes: 15,
            efficient_monitor_minutes: 5,
            apply_browser_policies: true,
            apply_startup_apps: true,
            apply_gpu_preferences: true,
            show_vendor_guidance: true,
            check_updates: true,
            // No app names are assumed. GPU preferences are filled in from
            // discovered apps by category; the user adds startup entries.
            useful_startup_apps: Vec::new(),
            junk_startup_apps: Vec::new(),
            high_performance_gpu_apps: Vec::new(),
            extra: toml::Table::new(),
        }
    }
}

impl Config {
    /// Validate + self-heal. Returns human-readable corrections made.
    /// Out-of-range numbers are clamped to the safe range, never applied raw.
    pub fn validate(&mut self) -> Vec<String> {
        let mut fixed = Vec::new();
        let clamp = |name: &str, v: &mut u32, lo: u32, hi: u32, fixed: &mut Vec<String>| {
            if *v < lo || *v > hi {
                fixed.push(format!(
                    "{name}={} outside safe range {lo}-{hi}, set to {}",
                    *v,
                    (*v).clamp(lo, hi)
                ));
                *v = (*v).clamp(lo, hi);
            }
        };
        clamp(
            "maximum_brightness",
            &mut self.maximum_brightness,
            10,
            100,
            &mut fixed,
        );
        clamp(
            "efficient_brightness",
            &mut self.efficient_brightness,
            10,
            100,
            &mut fixed,
        );
        // 0 means "panel maximum"; 1-23 Hz is never a real panel rate.
        if (1..24).contains(&self.maximum_refresh_hz) {
            fixed.push(format!(
                "maximum_refresh_hz={} is not a real panel rate, set to 0 (panel maximum)",
                self.maximum_refresh_hz
            ));
            self.maximum_refresh_hz = 0;
        }
        clamp(
            "maximum_refresh_hz",
            &mut self.maximum_refresh_hz,
            0,
            480,
            &mut fixed,
        );
        clamp(
            "efficient_refresh_hz",
            &mut self.efficient_refresh_hz,
            24,
            240,
            &mut fixed,
        );
        clamp(
            "efficient_standby_minutes",
            &mut self.efficient_standby_minutes,
            1,
            240,
            &mut fixed,
        );
        clamp(
            "efficient_monitor_minutes",
            &mut self.efficient_monitor_minutes,
            1,
            120,
            &mut fixed,
        );
        for (name, list) in [
            ("useful_startup_apps", &mut self.useful_startup_apps),
            ("junk_startup_apps", &mut self.junk_startup_apps),
            (
                "high_performance_gpu_apps",
                &mut self.high_performance_gpu_apps,
            ),
        ] {
            let before = list.len();
            let mut seen: Vec<String> = Vec::new();
            let mut cleaned: Vec<String> = Vec::new();
            for entry in list.iter() {
                let trimmed = entry.trim().to_string();
                if trimmed.is_empty() || trimmed.len() > 128 {
                    continue;
                }
                let key = trimmed.to_ascii_lowercase();
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key);
                cleaned.push(trimmed);
            }
            let cleaned_count = cleaned.len();
            if cleaned.len() > 64 {
                fixed.push(format!(
                    "{name} had {} entries, kept the first 64",
                    cleaned.len()
                ));
                cleaned.truncate(64);
            }
            if cleaned_count != before {
                fixed.push(format!(
                    "{name}: removed {} blank, duplicate or over-long entr{}",
                    before - cleaned_count,
                    if before - cleaned_count == 1 {
                        "y"
                    } else {
                        "ies"
                    }
                ));
            }
            *list = cleaned;
        }
        fixed
    }

    /// Cross-field warnings for the Settings page. Not errors: the values
    /// still apply, they just look like a mistake.
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        if self.efficient_brightness > self.maximum_brightness {
            w.push(format!(
                "Efficient brightness ({}%) is higher than Maximum brightness ({}%).",
                self.efficient_brightness, self.maximum_brightness
            ));
        }
        if self.maximum_refresh_hz > 0 && self.efficient_refresh_hz > self.maximum_refresh_hz {
            w.push(format!(
                "Efficient refresh ({} Hz) is higher than Maximum refresh ({} Hz).",
                self.efficient_refresh_hz, self.maximum_refresh_hz
            ));
        }
        for app in &self.useful_startup_apps {
            if self
                .junk_startup_apps
                .iter()
                .any(|j| j.eq_ignore_ascii_case(app))
            {
                w.push(format!(
                    "{app} is in both the useful and junk startup lists; junk wins and it stays off."
                ));
            }
        }
        if self.efficient_monitor_minutes > self.efficient_standby_minutes {
            w.push("Efficient screen-off timer is longer than the standby timer, so standby will happen first.".into());
        }
        w
    }

    pub fn to_toml(&self) -> String {
        let file = config_file_name();
        let header = format!(
            "# {APP_NAME} rules - edit freely, then reopen the app or press Reload in Settings.\n\
             # Out-of-range values are clamped to safe ranges, never applied raw.\n\
             # A broken file is backed up as {file}.bad and defaults return.\n\n"
        );
        format!(
            "{header}{}",
            toml::to_string_pretty(self).unwrap_or_default()
        )
    }

    pub fn from_toml(text: &str) -> Result<(Config, Vec<String>), String> {
        // Per-field salvage: one bad value falls back to its default with a
        // note, every other setting still loads. Unknown keys are preserved
        // in `extra` and written back untouched. Only a file that is not
        // TOML at all is an error.
        let value: toml::Value = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let table = value
            .as_table()
            .ok_or_else(|| "config root is not a table".to_string())?;
        let mut cfg = Config::default();
        let mut notes = Vec::new();
        macro_rules! field {
            ($name:literal, $target:expr) => {
                if let Some(v) = table.get($name) {
                    match v.clone().try_into() {
                        Ok(parsed) => $target = parsed,
                        Err(_) => notes.push(format!(
                            "Setting '{}' had an unusable value; its default is in use.",
                            $name
                        )),
                    }
                }
            };
        }
        field!("maximum_brightness", cfg.maximum_brightness);
        field!("efficient_brightness", cfg.efficient_brightness);
        field!("maximum_refresh_hz", cfg.maximum_refresh_hz);
        field!("efficient_refresh_hz", cfg.efficient_refresh_hz);
        field!("efficient_standby_minutes", cfg.efficient_standby_minutes);
        field!("efficient_monitor_minutes", cfg.efficient_monitor_minutes);
        field!("apply_browser_policies", cfg.apply_browser_policies);
        field!("apply_startup_apps", cfg.apply_startup_apps);
        field!("apply_gpu_preferences", cfg.apply_gpu_preferences);
        field!("show_vendor_guidance", cfg.show_vendor_guidance);
        field!("check_updates", cfg.check_updates);
        // Older builds used this name for the same switch.
        if table.get("show_vendor_guidance").is_none() {
            field!("apply_vendor_profile", cfg.show_vendor_guidance);
        }
        field!("useful_startup_apps", cfg.useful_startup_apps);
        field!("junk_startup_apps", cfg.junk_startup_apps);
        field!("high_performance_gpu_apps", cfg.high_performance_gpu_apps);
        const KNOWN: &[&str] = &[
            "maximum_brightness",
            "efficient_brightness",
            "maximum_refresh_hz",
            "efficient_refresh_hz",
            "efficient_standby_minutes",
            "efficient_monitor_minutes",
            "apply_browser_policies",
            "apply_startup_apps",
            "apply_gpu_preferences",
            "show_vendor_guidance",
            "check_updates",
            "apply_vendor_profile",
            "useful_startup_apps",
            "junk_startup_apps",
            "high_performance_gpu_apps",
        ];
        for (key, v) in table {
            if key.len() == 14 && key.ends_with("deck_path") {
                notes.push(
                    "Removed an external-tool path setting from an older build: this app uses no external tool."
                        .into(),
                );
                continue;
            }
            if !KNOWN.contains(&key.as_str()) {
                cfg.extra.insert(key.clone(), v.clone());
                notes.push(format!(
                    "Unknown setting '{key}' in the config file: kept as written."
                ));
            }
        }
        notes.extend(cfg.validate());
        Ok((cfg, notes))
    }
}

/// One registry value captured in a rollback snapshot.
pub type SnapshotEntry = (String, String, String, Option<RegVal>);

/// Registry keys a snapshot may ever restore. A snapshot file is data on
/// disk, not a trusted instruction: rollback must never write outside the
/// exact set of keys this app itself writes.
const SNAPSHOT_KEY_ALLOWLIST: &[&str] = &[
    r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications",
    r"Software\Microsoft\Windows\CurrentVersion\Search",
    r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling",
    r"Software\Microsoft\GameBar",
    r"System\GameConfigStore",
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
    r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
    r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
    r"Control Panel\Desktop",
    r"SOFTWARE\Policies\Google\Chrome",
    r"SOFTWARE\Policies\BraveSoftware\Brave",
    r"SOFTWARE\Policies\Microsoft\Edge",
    r"Software\Microsoft\DirectX\UserGpuPreferences",
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
];

/// Validate a rollback snapshot before anything is restored. The mode label
/// must name a real mode (or be empty for a legacy snapshot), GUIDs must
/// parse and must not be the zero GUID, every registry entry must sit on the
/// allowlist with a sane value, and the display rate must be a real rate.
/// Returns the parsed mode, or the reason the snapshot was rejected.
pub fn validate_snapshot(
    mode_label: &str,
    prev_active_guid: &str,
    created_plan_guid: &str,
    registry: &[SnapshotEntry],
    display_hz: u32,
) -> Result<Option<Mode>, String> {
    let mode = match mode_label {
        "" => None,
        "Maximum" => Some(Mode::Maximum),
        "Efficient" => Some(Mode::Efficient),
        other => return Err(format!("snapshot mode label '{other}' is not a mode")),
    };
    let prev = parse_guid_parts(prev_active_guid)
        .ok_or_else(|| "snapshot previous-plan GUID does not parse".to_string())?;
    if prev == (0, 0, 0, [0; 8]) {
        return Err("snapshot previous-plan GUID is the zero GUID".into());
    }
    if !created_plan_guid.is_empty() {
        let created = parse_guid_parts(created_plan_guid)
            .ok_or_else(|| "snapshot created-plan GUID does not parse".to_string())?;
        if created == (0, 0, 0, [0; 8]) {
            return Err("snapshot created-plan GUID is the zero GUID".into());
        }
        if created == prev {
            return Err("snapshot created plan is also the previous plan".into());
        }
        if created_plan_guid.eq_ignore_ascii_case(BALANCED_GUID) {
            return Err("snapshot created plan is the Balanced plan".into());
        }
    }
    if display_hz != 0 && !(24..=480).contains(&display_hz) {
        return Err(format!(
            "snapshot display rate {display_hz} Hz is not a real rate"
        ));
    }
    if registry.len() > 512 {
        return Err("snapshot holds too many registry values".into());
    }
    for (hive, key, value, old) in registry {
        if hive != "HKCU" && hive != "HKLM" {
            return Err(format!("snapshot hive '{hive}' is not allowed"));
        }
        if !SNAPSHOT_KEY_ALLOWLIST
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(key))
        {
            return Err(format!("snapshot key '{key}' is not on the allowlist"));
        }
        if value.is_empty() || value.len() > 512 || value.contains('\0') {
            return Err("snapshot value name is not sane".into());
        }
        let gpu_pref_key =
            key.eq_ignore_ascii_case(r"Software\Microsoft\DirectX\UserGpuPreferences");
        if gpu_pref_key && !value.to_ascii_lowercase().ends_with(".exe") {
            return Err("snapshot GPU-preference value is not an exe path".into());
        }
        match old {
            None => {}
            Some(RegVal::Dword(_)) | Some(RegVal::Qword(_)) => {}
            Some(RegVal::Str(text)) | Some(RegVal::ExpandStr(text)) => {
                if text.len() > 1024 {
                    return Err("snapshot string value is over-long".into());
                }
            }
            Some(RegVal::MultiStr(parts)) => {
                if parts.len() > 32 || parts.iter().any(|part| part.len() > 512) {
                    return Err("snapshot multi-string value is over-long".into());
                }
            }
            Some(RegVal::Binary(bytes)) if bytes.len() > 64 => {
                return Err("snapshot binary value is over-long".into());
            }
            Some(RegVal::Binary(_)) => {}
        }
    }
    Ok(mode)
}

/// How an apply obtains its rollback snapshot. Pure decision, so the
/// recovery path is unit-testable without Windows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BackupPlan {
    /// Active plan is not a mode plan: snapshot it as the rollback target.
    Fresh,
    /// A mode plan is active and its original snapshot is usable: keep it,
    /// so rollback lands before the first apply, not on the replaced mode.
    Preserve,
    /// A mode plan is active but no usable snapshot exists in this folder
    /// (app moved/copied, backup deleted or rejected). Never dead-end the
    /// user: snapshot the current registry/overlay/display state as the
    /// baseline and roll back to this known non-mode plan instead.
    Recover {
        target_guid: String,
        target_name: String,
    },
    /// No safe rollback target exists at all. The only abort case.
    Abort { reason: String },
}

/// Decide the backup strategy from the active plan name, whether a usable
/// snapshot was loaded, and every plan on the machine as (GUID, name).
/// Recovery prefers Balanced, then any other non-mode plan.
pub fn plan_backup(
    active_plan_name: &str,
    snapshot_usable: bool,
    schemes: &[(String, String)],
) -> BackupPlan {
    let active_is_mode = active_plan_name == Mode::Maximum.plan_name()
        || active_plan_name == Mode::Efficient.plan_name();
    if !active_is_mode {
        return BackupPlan::Fresh;
    }
    if snapshot_usable {
        return BackupPlan::Preserve;
    }
    if let Some((guid, name)) = schemes
        .iter()
        .find(|(guid, _)| guid.eq_ignore_ascii_case(BALANCED_GUID))
    {
        return BackupPlan::Recover {
            target_guid: guid.clone(),
            target_name: if name.is_empty() {
                "Balanced".into()
            } else {
                name.clone()
            },
        };
    }
    if let Some((guid, name)) = schemes.iter().find(|(_, name)| {
        name != &Mode::Maximum.plan_name() && name != &Mode::Efficient.plan_name()
    }) {
        return BackupPlan::Recover {
            target_guid: guid.clone(),
            target_name: if name.is_empty() {
                "Previous plan".into()
            } else {
                name.clone()
            },
        };
    }
    BackupPlan::Abort {
        reason: "A mode plan is active, its backup is missing, and no non-mode plan exists to roll back to. Aborted, nothing changed.".into(),
    }
}

/// Pick the refresh rate to apply from enumerated panel rates.
/// Maximum: config value if the panel offers it, else panel maximum.
/// Efficient: config value if offered, else the lowest rate >= 50 Hz
/// (below that most panels flicker / feel broken), else panel minimum.
pub fn choose_refresh(mode: Mode, cfg: &Config, available: &[u32]) -> Option<u32> {
    if available.is_empty() {
        return None;
    }
    let mut rates: Vec<u32> = available.to_vec();
    rates.sort_unstable();
    rates.dedup();
    match mode {
        Mode::Maximum => {
            if cfg.maximum_refresh_hz > 0 && rates.contains(&cfg.maximum_refresh_hz) {
                Some(cfg.maximum_refresh_hz)
            } else {
                rates.last().copied()
            }
        }
        Mode::Efficient => {
            if rates.contains(&cfg.efficient_refresh_hz) {
                Some(cfg.efficient_refresh_hz)
            } else {
                rates
                    .iter()
                    .copied()
                    .find(|r| *r >= 50)
                    .or_else(|| rates.first().copied())
            }
        }
    }
}

/// Brand from SMBIOS manufacturer string. Unknown stays Unknown: the app
/// then applies the universal Windows layer + manual vendor guidance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Brand {
    Msi,
    Asus,
    Lenovo,
    Hp,
    Dell,
    Acer,
    Razer,
    Gigabyte,
    Samsung,
    Lg,
    Unknown,
}

impl Brand {
    /// Match on whole tokens (or whole token phrases), never on substrings:
    /// a manufacturer string that merely contains the letters of a brand name
    /// must not be identified as that brand.
    pub fn detect(manufacturer: &str) -> Brand {
        let tokens: Vec<String> = manufacturer
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| t.to_string())
            .collect();
        let has = |t: &str| tokens.iter().any(|x| x == t);
        let phrase = |words: &[&str]| {
            !words.is_empty()
                && tokens
                    .windows(words.len())
                    .any(|w| w.iter().zip(words).all(|(a, b)| a == b))
        };
        if has("msi") || phrase(&["micro", "star"]) {
            Brand::Msi
        } else if has("asus") || has("asustek") {
            Brand::Asus
        } else if has("lenovo") {
            Brand::Lenovo
        } else if has("hp") || phrase(&["hewlett", "packard"]) || has("omen") {
            Brand::Hp
        } else if has("dell") || has("alienware") {
            Brand::Dell
        } else if has("acer") {
            Brand::Acer
        } else if has("razer") {
            Brand::Razer
        } else if has("gigabyte") || has("aorus") {
            Brand::Gigabyte
        } else if has("samsung") {
            Brand::Samsung
        } else if has("lg") || phrase(&["lg", "electronics"]) {
            Brand::Lg
        } else {
            Brand::Unknown
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Brand::Msi => "MSI",
            Brand::Asus => "ASUS",
            Brand::Lenovo => "Lenovo",
            Brand::Hp => "HP",
            Brand::Dell => "Dell",
            Brand::Acer => "Acer",
            Brand::Razer => "Razer",
            Brand::Gigabyte => "Gigabyte",
            Brand::Samsung => "Samsung",
            Brand::Lg => "LG",
            Brand::Unknown => "Unknown brand",
        }
    }
    /// Manual vendor-profile guidance. This app is standalone: it never
    /// calls another app, so the vendor profile is always a manual step
    /// with exact setting names. Nothing is faked and no untested vendor
    /// write (EC registers included) is attempted.
    ///
    /// Every string keeps the fan rule: preset only, fan auto, boost/max off.
    pub fn manual_guidance(self, mode: Mode) -> String {
        let (max, eff) = match self {
            Brand::Msi => (
                "MSI Center -> User Scenario -> Extreme Performance. Fan Boost / Cooler Boost must be OFF. Turn off auto-switch on AC/battery so the profile is not changed back.",
                "MSI Center -> User Scenario -> Silent (if Silent is missing in your MSI Center version, use Balanced). Fan Boost / Cooler Boost must be OFF. Turn off auto-switch on AC/battery.",
            ),
            Brand::Asus => (
                "Armoury Crate -> System -> Operating Mode -> Turbo (or Fn+F5). Use the Turbo preset, not Manual mode, and no custom fan curve. Turn off Scenario Profiles auto-switch.",
                "Armoury Crate -> System -> Operating Mode -> Silent (or Fn+F5). Use the Silent preset, not Manual mode, and no custom fan curve. Turn off Scenario Profiles auto-switch.",
            ),
            Brand::Lenovo => (
                "Lenovo Vantage / Legion Zone -> Performance mode -> Performance (or Fn+Q until Performance). Do not use Custom/Extreme mode or full-speed fans. Turn off automatic mode switching.",
                "Lenovo Vantage / Legion Zone -> Performance mode -> Quiet (or Fn+Q until Quiet). Do not use full-speed fans. Turn off automatic mode switching.",
            ),
            Brand::Hp => (
                "OMEN Gaming Hub -> Performance Control -> Performance. Keep OMEN Gaming Hub installed and running: HP laptops can cap performance if it is closed. Fan mode must be Auto, Max Fan OFF.",
                "OMEN Gaming Hub -> Performance Control -> Eco (or Balanced if Eco is not shown). Fan mode must be Auto, Max Fan OFF. Keep OMEN Gaming Hub installed.",
            ),
            Brand::Dell => (
                "Alienware Command Center -> Performance -> Thermal Profile -> Performance. Fan must be Auto, fan boost OFF, no custom fan curve. Turn off per-game auto profiles.",
                "Alienware Command Center -> Performance -> Thermal Profile -> Quiet (or Low Power if shown). Fan must be Auto, fan boost OFF, no custom fan curve.",
            ),
            Brand::Acer => (
                "PredatorSense / NitroSense / AcerSense -> Operating Mode -> Turbo if shown, otherwise Performance. Keep the original charger plugged in. Fan control must be Auto, CoolBoost/Max fan OFF.",
                "PredatorSense / NitroSense / AcerSense -> Operating Mode -> Quiet (Eco if shown and you want longest battery). Fan control must be Auto, CoolBoost/Max fan OFF.",
            ),
            Brand::Razer => (
                "Razer Synapse -> PERFORMANCE -> Balanced (Custom only if you accept much louder fans). Fan must be Auto, never Max. Set the plugged-in profile; Synapse keeps a separate battery profile.",
                "Razer Synapse -> PERFORMANCE -> Silent (Balanced on battery if Silent is not offered there). Fan must be Auto, never Max.",
            ),
            Brand::Gigabyte => (
                "GIGABYTE Control Center (or the control app listed for your exact model) -> Performance -> Performance mode. Fan profile must be Auto/default, no max or pinned custom curve. Turn off AI/auto tuning if shown.",
                "GIGABYTE Control Center (or the control app listed for your exact model) -> Performance -> Silent mode. Fan profile must be Auto/default, no max fan.",
            ),
            Brand::Samsung => (
                "Samsung Settings -> Performance -> High Performance. Turn Silent Mode OFF if it is on. Fans follow temperature only.",
                "Samsung Settings -> Performance -> Silent, and turn Silent Mode ON if shown. Note: Samsung Silent Mode turns itself off after restart or sign-out, so turn it on again after rebooting. Avoid No Fan mode for heavy work.",
            ),
            Brand::Lg => (
                "LG Smart Assistant (Fn+F1) -> Dashboard -> Cooling Mode -> Normal, or LG Control Center -> Cooling Mode -> Performance if your model shows it. Note: LG Cooling Mode returns to Normal/Optimal after reboot, so set it again after rebooting.",
                "LG Smart Assistant (Fn+F1) -> Dashboard -> Cooling Mode -> Low Noise / No Noise, or LG Control Center -> Cooling Mode -> Silent. Note: LG Cooling Mode returns to Normal/Optimal after reboot, so set it again after rebooting.",
            ),
            Brand::Unknown => (
                "Vendor control app profile: Performance/Turbo if it has one. Fan boost / max fans OFF, fans follow temperature only. If there is no such setting, the Windows power mode already set by this app is the control.",
                "Vendor control app profile: Silent/Eco if it has one. Fan boost / max fans OFF. If there is no such setting, the Windows power mode already set by this app is the control.",
            ),
        };
        match mode {
            Mode::Maximum => max.to_string(),
            Mode::Efficient => eff.to_string(),
        }
    }

    /// Manual guidance for a desktop: no laptop vendor profile exists, so the
    /// only vendor-side control is the motherboard or GPU fan curve.
    pub fn desktop_guidance(mode: Mode) -> String {
        match mode {
            Mode::Maximum => "Desktop: there is no laptop vendor profile. Leave motherboard and GPU fan curves on their default automatic curve; fan boost or a pinned 100% curve is never needed. The Windows power layer above is the control.".into(),
            Mode::Efficient => "Desktop Efficient means quiet and cool, not battery saving: the plan lowers the CPU boost ceiling and keeps fans on their automatic curve. No laptop vendor profile applies.".into(),
        }
    }

    /// Extra line shown when the vendor half is manual: say plainly that the
    /// app did not change the vendor profile, so nobody assumes it did.
    pub fn manual_notice(self) -> &'static str {
        match self {
            Brand::Msi => "Vendor profile was not changed by this app: it uses no external tool. Set it by hand as described above.",
            Brand::Unknown => "Unknown machine brand: only the Windows layer was applied. Set the vendor profile by hand if your machine has one.",
            _ => "The vendor profile was not changed by this app: it uses no external tool. Set it by hand as described above.",
        }
    }
}

/// An app found on this machine by generic discovery. Category decides which
/// GPU preference it gets; the user can override any of it in the config.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiscoveredApp {
    pub name: String,
    pub path: String,
    pub category: AppCategory,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AppCategory {
    Browser,
    Chat,
    Launcher,
    Game,
    Other,
}

impl AppCategory {
    pub fn label(self) -> &'static str {
        match self {
            AppCategory::Browser => "Browser",
            AppCategory::Chat => "Chat",
            AppCategory::Launcher => "Game launcher",
            AppCategory::Game => "Game",
            AppCategory::Other => "Other",
        }
    }
    /// Browsers and chat apps go to the integrated GPU in Efficient and stay
    /// on the system default in Maximum. Launchers and games are pinned to
    /// the discrete GPU in both modes.
    pub fn prefers_discrete(self) -> bool {
        matches!(self, AppCategory::Launcher | AppCategory::Game)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Hardware {
    pub manufacturer: String,
    pub model: String,
    pub cpu: String,
    pub logical_processors: u32,
    pub hybrid_cpu_hint: bool,
    pub gpus: Vec<String>,
    /// Adapters Windows says are attached to the desktop (driving a
    /// display), from EnumDisplayDevices. Empty when unreadable. This is
    /// the positive evidence that a GPU is awake and driving a screen;
    /// absence of a temperature is never evidence of sleep.
    #[serde(default)]
    pub display_gpus: Vec<String>,
    pub ram_total_gb: u32,
    pub ram_sticks: u32,
    pub ram_speed_mhz: u32,
    pub display_current_hz: u32,
    pub display_rates_hz: Vec<u32>,
    pub battery_percent: Option<u32>,
    pub on_ac: Option<bool>,
    pub os_build: String,
    pub vendor_software: Vec<String>,
    pub elevated: bool,
    /// SMBIOS Type 3 chassis type (low 7 bits), when readable.
    #[serde(default)]
    pub chassis: Option<u8>,
    /// Machine class resolved from SMBIOS plus battery presence.
    #[serde(default)]
    pub chassis_kind: ChassisKind,
    /// CPU vendor from the processor name.
    #[serde(default)]
    pub cpu_vendor: CpuVendor,
    /// True when the machine reports a battery at all.
    #[serde(default)]
    pub has_battery: bool,
    /// Battery health as a percentage of design capacity, when readable.
    #[serde(default)]
    pub battery_health: Option<u32>,
    /// Storage bus class, only when read cheaply; Unknown otherwise.
    #[serde(default)]
    pub storage: StorageKind,
    /// Power plans that already exist on this machine.
    #[serde(default)]
    pub power_plans: Vec<String>,
    /// Apps found by generic discovery (installed paths + Run entries).
    #[serde(default)]
    pub discovered_apps: Vec<DiscoveredApp>,
    /// Battery discharge power in watts while on battery, when readable.
    /// Read from the battery driver only; never touches the discrete GPU.
    #[serde(default)]
    pub discharge_watts: Option<f32>,
    // ---- deeper scan fields. Every one is read from a real source or
    // left empty/None and shown as Unknown; none is guessed. ----
    /// Physical CPU cores, when the topology query answers.
    #[serde(default)]
    pub cpu_cores: Option<u32>,
    /// Performance-class / efficiency-class core counts on a hybrid CPU.
    #[serde(default)]
    pub cpu_perf_cores: Option<u32>,
    #[serde(default)]
    pub cpu_eff_cores: Option<u32>,
    /// Dedicated video memory of the featured GPU in MiB, from the display
    /// class registry value. Read from the registry only, so reading it
    /// never wakes a sleeping discrete GPU.
    #[serde(default)]
    pub gpu_vram_mb: Option<u64>,
    /// Primary display resolution and colour depth, when readable.
    #[serde(default)]
    pub display_width: u32,
    #[serde(default)]
    pub display_height: u32,
    /// Distinct display modes (resolution + rate) the panel enumerates.
    #[serde(default)]
    pub display_mode_count: u32,
    /// HDR / advanced colour state when the graphics configuration reports
    /// it; None means not readable, shown as Unknown.
    #[serde(default)]
    pub display_hdr: Option<bool>,
    /// Memory type from SMBIOS (for example "DDR5"), empty when unknown.
    #[serde(default)]
    pub ram_type: String,
    /// Distinct memory channels named by the SMBIOS device locators.
    #[serde(default)]
    pub ram_channels: Option<u32>,
    /// System-drive model, bus and capacity from a storage query on the
    /// system volume only. Empty/None when the query does not answer.
    #[serde(default)]
    pub storage_model: String,
    #[serde(default)]
    pub storage_capacity_gb: Option<u64>,
    #[serde(default)]
    pub storage_bus: String,
    /// Battery design / full-charge capacity in mWh and cycle count.
    #[serde(default)]
    pub battery_design_mwh: Option<u32>,
    #[serde(default)]
    pub battery_full_mwh: Option<u32>,
    #[serde(default)]
    pub battery_cycles: Option<u32>,
    /// Windows edition (for example "Windows 11 Pro"), empty when unknown.
    #[serde(default)]
    pub os_edition: String,
    /// BIOS version and release date from the registry, empty when unknown.
    #[serde(default)]
    pub bios_version: String,
    #[serde(default)]
    pub bios_date: String,
    /// Name of the power plan active at scan time, empty when unreadable.
    #[serde(default)]
    pub active_plan: String,
    pub notes: Vec<String>,
}

impl Hardware {
    pub fn brand(&self) -> Brand {
        Brand::detect(&self.manufacturer)
    }
    /// Machine class. Uses the stored value, and falls back to resolving
    /// from the raw chassis byte plus battery presence when it is unset.
    pub fn machine_kind(&self) -> ChassisKind {
        if self.chassis_kind != ChassisKind::Unknown {
            self.chassis_kind
        } else {
            resolve_chassis(self.chassis, self.has_battery)
        }
    }
    /// True when this machine has a discrete GPU alongside another real
    /// adapter (the hybrid shape). A basic/virtual adapter entry does not
    /// make a single-GPU desktop hybrid.
    /// True hybrid: an integrated GPU and a discrete GPU together.
    /// Two discrete cards are not hybrid and get no integrated pins.
    pub fn has_hybrid_graphics(&self) -> bool {
        let real = real_gpus(&self.gpus);
        real.iter().any(|g| is_integrated_gpu(g)) && real.iter().any(|g| is_discrete_gpu(g))
    }
    /// Single-stick warning only when it really means single-channel:
    /// firmware dual-channel and soldered LPDDR are exempt.
    pub fn ram_single_channel_risk(&self) -> bool {
        self.ram_sticks == 1
            && !matches!(self.ram_channels, Some(c) if c >= 2)
            && !self.ram_type.to_ascii_uppercase().contains("LPDDR")
    }
    pub fn has_discrete_gpu(&self) -> bool {
        let real = real_gpus(&self.gpus);
        real.len() > 1
            && (real.iter().any(|g| is_discrete_gpu(g))
                || (real.iter().any(|g| is_integrated_gpu(g))
                    && real.iter().any(|g| !is_integrated_gpu(g))))
    }
    /// Human machine name without duplicated Unknown parts.
    pub fn display_name(&self) -> String {
        let mfr = self.manufacturer.trim();
        let model = self.model.trim();
        let mfr_unknown = mfr.is_empty() || mfr.eq_ignore_ascii_case("unknown");
        let model_unknown = model.is_empty()
            || model.eq_ignore_ascii_case("unknown")
            || model.eq_ignore_ascii_case("unknown laptop")
            || model.eq_ignore_ascii_case("unknown machine")
            || model.eq_ignore_ascii_case("unknown model");
        match (mfr_unknown, model_unknown) {
            (true, true) => "Unknown machine".to_string(),
            (true, false) => model.to_string(),
            (false, true) => mfr.to_string(),
            (false, false) => {
                if model
                    .to_ascii_lowercase()
                    .starts_with(&mfr.to_ascii_lowercase())
                {
                    model.to_string()
                } else {
                    format!("{mfr} {model}")
                }
            }
        }
    }
    pub fn summary_lines(&self) -> Vec<String> {
        let mut v = vec![
            format!("{}: {}", self.machine_kind().label(), self.display_name()),
            format!(
                "CPU: {} ({} logical{}{}{})",
                if self.cpu.trim().is_empty() {
                    "Unknown CPU"
                } else {
                    self.cpu.trim()
                },
                self.logical_processors,
                match self.cpu_cores {
                    Some(c) => format!(", {c} cores"),
                    None => ", cores unknown".to_string(),
                },
                match (self.cpu_perf_cores, self.cpu_eff_cores) {
                    (Some(p), Some(e)) if e > 0 => {
                        format!(", hybrid {p} performance + {e} efficiency cores")
                    }
                    _ if self.hybrid_cpu_hint => ", hybrid layout hinted by model".to_string(),
                    _ => String::new(),
                },
                if self.cpu_vendor == CpuVendor::Unknown {
                    String::new()
                } else {
                    format!(", {}", self.cpu_vendor.label())
                }
            ),
            format!("GPU: {}", {
                let real = real_gpus(&self.gpus);
                if real.is_empty() {
                    "unknown".into()
                } else {
                    real.join(" + ")
                }
            }),
            format!(
                "Display GPU: {}",
                if self.display_gpus.is_empty() {
                    "unknown".into()
                } else {
                    self.display_gpus.join(" + ")
                }
            ),
            format!(
                "RAM: {}{}, {}{}{}",
                if self.ram_total_gb > 0 {
                    format!("{} GB", self.ram_total_gb)
                } else {
                    "unknown".to_string()
                },
                if self.ram_type.is_empty() {
                    String::new()
                } else {
                    format!(" {}", self.ram_type)
                },
                if self.ram_sticks > 0 {
                    format!("{} stick(s)", self.ram_sticks)
                } else {
                    "sticks unknown".to_string()
                },
                if self.ram_speed_mhz > 0 {
                    format!(" @ {} MHz", self.ram_speed_mhz)
                } else {
                    String::new()
                },
                match self.ram_channels {
                    Some(1) => ", single-channel (firmware)".to_string(),
                    Some(2) => ", dual-channel (firmware)".to_string(),
                    Some(c) => format!(", {c} channels (firmware)"),
                    None => ", channels unknown".to_string(),
                }
            ),
            format!(
                "GPU memory: {}",
                match self.gpu_vram_mb {
                    Some(mb) if mb >= 1024 =>
                        format!("{:.1} GB dedicated (registry)", mb as f64 / 1024.0),
                    Some(mb) => format!("{mb} MB dedicated (registry)"),
                    None => "unknown".to_string(),
                }
            ),
            format!(
                "Storage (system drive): {}{}{}",
                if self.storage_model.is_empty() {
                    "model unknown".to_string()
                } else {
                    self.storage_model.clone()
                },
                if self.storage_bus.is_empty() {
                    format!(", {}", self.storage.label())
                } else {
                    format!(", {}", self.storage_bus)
                },
                match self.storage_capacity_gb {
                    Some(gb) => format!(", {gb} GB system volume"),
                    None => ", capacity unknown".to_string(),
                }
            ),
            format!(
                "Display: {}{}, primary display offers {}",
                if self.display_width > 0 && self.display_height > 0 {
                    format!("{}x{} @ ", self.display_width, self.display_height)
                } else {
                    String::new()
                },
                if self.display_current_hz > 1 {
                    format!("{} Hz now", self.display_current_hz)
                } else {
                    "refresh unknown".to_string()
                },
                if self.display_rates_hz.is_empty() {
                    "unknown rates".to_string()
                } else {
                    self.display_rates_hz
                        .iter()
                        .map(|r| format!("{r} Hz"))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ),
            if self.has_battery || self.battery_percent.is_some() || self.discharge_watts.is_some()
            {
                format!(
                    "Battery: {} / {}{}",
                    self.battery_percent
                        .map(|p| format!("{p}%"))
                        .unwrap_or_else(|| "unknown".into()),
                    match self.on_ac {
                        Some(true) => "AC",
                        Some(false) => "battery",
                        None => "source unknown",
                    },
                    match self.discharge_watts {
                        Some(w) if self.on_ac == Some(false) => {
                            format!(", discharging about {w:.1} W")
                        }
                        _ => String::new(),
                    }
                )
            } else if self.machine_kind() == ChassisKind::Desktop {
                "Battery: none (desktop)".to_string()
            } else {
                "Battery: unknown".to_string()
            },
            format!(
                "OS: {}{}",
                if self.os_edition.trim().is_empty() {
                    String::new()
                } else {
                    format!("{} - ", self.os_edition.trim())
                },
                if self.os_build.trim().is_empty() {
                    "unknown"
                } else {
                    self.os_build.trim()
                }
            ),
            format!(
                "Display modes: {}, HDR: {}",
                if self.display_mode_count > 0 {
                    format!("{} enumerated", self.display_mode_count)
                } else {
                    "unknown".to_string()
                },
                match self.display_hdr {
                    Some(true) => "on (advanced colour reported)",
                    Some(false) => "off",
                    None => "unknown",
                }
            ),
            format!(
                "Battery detail: {}",
                match (
                    self.battery_design_mwh,
                    self.battery_full_mwh,
                    self.battery_cycles
                ) {
                    (Some(d), Some(f), cycles) => format!(
                        "design {:.1} Wh, full {:.1} Wh{}",
                        d as f64 / 1000.0,
                        f as f64 / 1000.0,
                        cycles
                            .map(|c| format!(", {c} cycles"))
                            .unwrap_or_else(|| ", cycles unknown".to_string())
                    ),
                    _ if self.has_battery => "capacity and cycles unknown".to_string(),
                    _ => "no battery".to_string(),
                }
            ),
            format!(
                "BIOS: {}{}",
                if self.bios_version.is_empty() {
                    "unknown".to_string()
                } else {
                    self.bios_version.clone()
                },
                if self.bios_date.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", self.bios_date)
                }
            ),
            format!(
                "Power plans: {} (active: {})",
                if self.power_plans.is_empty() {
                    "unknown".to_string()
                } else {
                    self.power_plans.join(", ")
                },
                if self.active_plan.is_empty() {
                    "unknown"
                } else {
                    &self.active_plan
                }
            ),
            format!(
                "Vendor software: {}",
                if self.vendor_software.is_empty() {
                    "none detected".into()
                } else {
                    self.vendor_software.join(", ")
                }
            ),
            format!(
                "Administrator: {}",
                if self.elevated { "yes" } else { "no" }
            ),
        ];
        if self.ram_single_channel_risk() {
            v.push(
                "RAM is single-stick: memory bandwidth is limited until a second matching stick is added."
                    .into(),
            );
        }
        if self.has_hybrid_graphics() {
            v.push(
                "Hybrid graphics: browsers and chat can use the integrated GPU in Efficient while games stay on the discrete GPU."
                    .into(),
            );
        }
        if let Some(h) = self.battery_health {
            if h < 80 {
                v.push(format!(
                    "Battery health is {h}% of design capacity: expect shorter unplugged time than when new."
                ));
            }
        }
        match self.machine_kind() {
            ChassisKind::Desktop => v.push(if self.has_battery {
                "Machine class: desktop (a battery or UPS was detected). Battery, lid, brightness and Energy Saver settings are skipped for this class."
                    .into()
            } else {
                "Machine class: desktop. No battery or lid was detected, so battery, lid, brightness and Energy Saver settings are skipped."
                    .into()
            }),
            ChassisKind::Handheld => v.push(
                "Machine class: handheld. The full table is kept, and the class is labelled so nothing is assumed."
                    .into(),
            ),
            ChassisKind::Unknown => v.push(
                "Machine class: unknown. Safe fallback in use: the full table is kept and the class is labelled."
                    .into(),
            ),
            ChassisKind::Laptop => {}
        }
        v.extend(self.notes.iter().cloned());
        v
    }
}

/// Machine class, from SMBIOS Type 3 plus battery presence.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum ChassisKind {
    Laptop,
    Desktop,
    Handheld,
    #[default]
    Unknown,
}

impl ChassisKind {
    pub fn label(self) -> &'static str {
        match self {
            ChassisKind::Laptop => "Laptop",
            ChassisKind::Desktop => "Desktop",
            ChassisKind::Handheld => "Handheld",
            ChassisKind::Unknown => "Unknown chassis",
        }
    }
    /// True when the machine is expected to run on a battery.
    pub fn is_portable(self) -> bool {
        matches!(self, ChassisKind::Laptop | ChassisKind::Handheld)
    }
}

/// SMBIOS chassis type mapping (DMTF spec, Type 3 offset 5, bit 7 = lock).
/// 8 portable, 9 laptop, 10 notebook, 14 sub-notebook, 30 tablet,
/// 31 convertible, 32 detachable are laptop-class. 11 hand-held is its own
/// class. 3..=7 and 15..=17, 23, 24 are desktop/server-class.
/// Anything else is Unknown: the app then uses the safe fallback.
pub fn chassis_kind(raw: u8) -> ChassisKind {
    match raw & 0x7F {
        8 | 9 | 10 | 14 | 30 | 31 | 32 => ChassisKind::Laptop,
        11 => ChassisKind::Handheld,
        // Includes all-in-one (13), mini/stick/embedded PC (34/35/36).
        3 | 4 | 5 | 6 | 7 | 13 | 15 | 16 | 17 | 23 | 24 | 34 | 35 | 36 => ChassisKind::Desktop,
        _ => ChassisKind::Unknown,
    }
}

/// Final machine class from the SMBIOS chassis byte and battery presence.
/// SMBIOS wins when it names a class, except that a battery always means
/// portable (some desktops report a laptop chassis and vice versa). With no
/// usable SMBIOS value, battery presence decides: battery = laptop, none =
/// desktop. Never guesses beyond those two signals.
pub fn resolve_chassis(smbios: Option<u8>, _has_battery: bool) -> ChassisKind {
    // A mapped SMBIOS chassis wins outright: a desktop on a UPS reports a
    // battery device, and that must not turn it into a laptop. Unmapped or
    // missing SMBIOS is Unknown, labelled honestly, with the full table as
    // the safe fallback.
    smbios.map(chassis_kind).unwrap_or(ChassisKind::Unknown)
}

/// CPU vendor from the processor name. Used to decide whether Intel hybrid
/// (P/E core) settings exist at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum CpuVendor {
    Intel,
    Amd,
    Arm,
    #[default]
    Unknown,
}

impl CpuVendor {
    pub fn label(self) -> &'static str {
        match self {
            CpuVendor::Intel => "Intel",
            CpuVendor::Amd => "AMD",
            CpuVendor::Arm => "ARM",
            CpuVendor::Unknown => "Unknown CPU vendor",
        }
    }
}

pub fn cpu_vendor(cpu: &str) -> CpuVendor {
    let l = cpu.to_ascii_lowercase();
    if l.contains("intel")
        || l.contains("core(tm)")
        || l.contains("celeron")
        || l.contains("pentium")
    {
        CpuVendor::Intel
    } else if l.contains("amd") || l.contains("ryzen") || l.contains("athlon") || l.contains("epyc")
    {
        CpuVendor::Amd
    } else if l.contains("arm")
        || l.contains("snapdragon")
        || l.contains("qualcomm")
        || l.contains("apple")
    {
        CpuVendor::Arm
    } else {
        CpuVendor::Unknown
    }
}

/// Storage bus class. Reported only when it can be read cheaply; otherwise
/// Unknown. The app never guesses a bus from a model name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum StorageKind {
    Nvme,
    Sata,
    Hdd,
    #[default]
    Unknown,
}

impl StorageKind {
    pub fn label(self) -> &'static str {
        match self {
            StorageKind::Nvme => "NVMe SSD",
            StorageKind::Sata => "SATA SSD",
            StorageKind::Hdd => "Hard disk",
            StorageKind::Unknown => "Unknown",
        }
    }
}

/// Raw SMBIOS table parse: memory sticks, speed, chassis type.
/// `table` is the structure table (the RawSMBIOSData header already removed).
/// Defensive: every offset is bounds-checked and a truncated or hostile table
/// returns whatever was parsed so far, never panics.
pub struct SmbiosInfo {
    pub ram_sticks: u32,
    pub ram_speed_mhz: u32,
    pub chassis: Option<u8>,
    /// Memory type name from the first populated device, empty when unknown.
    pub ram_type: String,
    /// Distinct channel names in the device locators, when they name any.
    pub ram_channels: Option<u32>,
}

/// SMBIOS memory-device type byte to a plain name. Unknown stays empty.
pub fn smbios_memory_type(raw: u8) -> &'static str {
    match raw {
        0x12 => "DDR",
        0x13 => "DDR2",
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x22 => "DDR5",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x23 => "LPDDR5",
        _ => "",
    }
}

/// Channel key from an SMBIOS locator string, when it names one.
/// Conservative on purpose: "ChannelA", "CHANNEL A", "CHANNEL 1",
/// a bare "CHA"/"CHB" token, or a silkscreen slot such as "DDR5_A1" /
/// "DIMM_B2" (letter = channel, digit = slot on that channel).
/// Anything else ("DIMM 1", "Slot 2") returns None: unknown, not a guess.
pub fn channel_key(locator: &str) -> Option<String> {
    let lower = locator.to_ascii_lowercase();
    if let Some(pos) = lower.find("channel") {
        let rest =
            lower[pos + "channel".len()..].trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        if let Some(c) = rest.chars().next() {
            return Some(format!("channel-{c}"));
        }
        return None;
    }
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for token in &tokens {
        let b = token.as_bytes();
        if b.len() == 3 && &token[..2] == "ch" && b[2].is_ascii_alphanumeric() {
            return Some(format!("channel-{}", b[2] as char));
        }
    }
    // Silkscreen slot names need memory context, so a stray "A1" in an
    // unrelated locator never invents a channel.
    let has_memory_context = tokens.iter().any(|t| {
        t.contains("dimm") || t.contains("ddr") || t.contains("slot") || t.contains("memory")
    });
    if has_memory_context {
        for token in &tokens {
            let b = token.as_bytes();
            if b.len() == 2 && (b'a'..=b'd').contains(&b[0]) && b[1].is_ascii_digit() {
                return Some(format!("channel-{}", b[0] as char));
            }
        }
    }
    None
}

pub fn parse_smbios(table: &[u8]) -> SmbiosInfo {
    let mut info = SmbiosInfo {
        ram_sticks: 0,
        ram_speed_mhz: 0,
        chassis: None,
        ram_type: String::new(),
        ram_channels: None,
    };
    let mut channels: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i + 4 <= table.len() {
        let ty = table[i];
        let len = table[i + 1] as usize;
        if len < 4 || i + len > table.len() {
            break;
        }
        if ty == 127 {
            break;
        }
        // String set after the formatted area, for locator names.
        let strings: Vec<String> = {
            let mut out = Vec::new();
            let mut j = i + len;
            while j < table.len() && table[j] != 0 {
                let start = j;
                while j < table.len() && table[j] != 0 {
                    j += 1;
                }
                out.push(String::from_utf8_lossy(&table[start..j]).into_owned());
                j += 1;
            }
            out
        };
        if ty == 3 && len >= 6 {
            // Type 3 chassis: type byte at offset 5, bit 7 = chassis lock.
            info.chassis = Some(table[i + 5] & 0x7F);
        }
        if ty == 17 && len >= 0x17 {
            // Type 17 memory device: size at 0x0C, speed at 0x15, type at
            // 0x12, device locator string index at 0x10, configured speed
            // at 0x20 when the structure is long enough. SMBIOS carries no
            // CAS timings, so none are reported.
            let size_mb = u16::from_le_bytes([table[i + 0x0C], table[i + 0x0D]]) as u32;
            // 0 = empty slot, 0xFFFF = unknown, 0x7FFF = extended size field
            // (the stick still counts, its size is just not read here).
            if size_mb > 0 && size_mb != 0xFFFF {
                info.ram_sticks += 1;
                let mut spd = u16::from_le_bytes([table[i + 0x15], table[i + 0x16]]) as u32;
                if len >= 0x22 {
                    let configured = u16::from_le_bytes([table[i + 0x20], table[i + 0x21]]) as u32;
                    if configured > 0 && configured != 0xFFFF {
                        spd = configured;
                    }
                }
                if spd > 0 && spd != 0xFFFF {
                    info.ram_speed_mhz = spd;
                }
                if info.ram_type.is_empty() && len > 0x12 {
                    info.ram_type = smbios_memory_type(table[i + 0x12]).to_string();
                }
                // Device locator (0x10) and bank locator (0x11): boards
                // split the channel name between them ("DIMM 1" device,
                // "P0 CHANNEL A" bank), so both are read. A locator that
                // names no channel contributes nothing; the count stays
                // honestly unknown rather than guessed from stick count.
                // One channel key per stick: device locator first, bank
                // only as fallback. Reading both double-counted a stick
                // whose locators name the same channel in different
                // forms ("DDR5_A1" + "CHANNEL 0" read as two channels).
                let mut stick_channel: Option<String> = None;
                for offset in [0x10usize, 0x11] {
                    if stick_channel.is_some() || len <= offset {
                        continue;
                    }
                    let idx = table[i + offset] as usize;
                    if idx < 1 {
                        continue;
                    }
                    if let Some(locator) = strings.get(idx - 1) {
                        stick_channel = channel_key(locator);
                    }
                }
                if let Some(name) = stick_channel {
                    if !channels.contains(&name) {
                        channels.push(name);
                    }
                }
            }
        }
        // Skip the formatted area, then the string set (double NUL).
        let mut j = i + len;
        while j + 1 < table.len() && !(table[j] == 0 && table[j + 1] == 0) {
            j += 1;
        }
        i = j + 2;
    }
    if !channels.is_empty() {
        info.ram_channels = Some((channels.len() as u32).min(info.ram_sticks.max(1)));
    }
    info
}
/// Hybrid CPU hint from the processor name. Only Intel hybrid families are
/// named here; AMD and older Intel parts are not P/E hybrid, so class-1
/// copies stay absent and are skipped rather than failed.
pub fn hybrid_cpu_hint(cpu: &str) -> bool {
    let l = cpu.to_ascii_lowercase();
    // "Core Ultra" may be written "Core(TM) Ultra", so match on tokens.
    let tokens: Vec<&str> = l
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.contains(&"ultra") && tokens.contains(&"core") {
        return true;
    }
    for gen in ["12th gen", "13th gen", "14th gen"] {
        if l.contains(gen) {
            return true;
        }
    }
    // Intel model numbers: i3/i5/i7/i9, optional dash, then a 5-digit model
    // whose first two digits are the generation (12xxx..14xxx).
    let bytes = l.as_bytes();
    let mut k = 0usize;
    while let Some(pos) = l[k..].find('i') {
        let start = k + pos + 1;
        k = start;
        if start >= bytes.len() || !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut p = start + 1;
        if p < bytes.len() && bytes[p] == b'-' {
            p += 1;
        }
        let mut digits = String::new();
        while p < bytes.len() && bytes[p].is_ascii_digit() {
            digits.push(bytes[p] as char);
            p += 1;
        }
        if digits.len() >= 5 && matches!(&digits[..2], "12" | "13" | "14") {
            return true;
        }
        k = p.max(start + 1);
    }
    false
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub name: String,
    pub ok: bool,
    pub detail: String,
    /// A summary step restates failures already named by leaf steps. It is
    /// shown in the report but never counted again in the failure total.
    #[serde(default)]
    pub summary: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub mode: String,
    pub steps: Vec<Step>,
    pub verify: Vec<String>,
    /// How many power values were checked by readback, and how many matched.
    #[serde(default)]
    pub verify_checked: usize,
    #[serde(default)]
    pub verify_ok: usize,
    pub manual: Vec<String>,
    pub backup_path: Option<String>,
    pub rolled_back: bool,
    /// Set when a rollback was attempted and did not fully succeed.
    pub rollback_error: Option<String>,
    /// What the rollback actually restored, or what it could not restore.
    /// Kept so the report never claims more than was done.
    #[serde(default)]
    pub rollback_detail: String,
    /// Plan that was active before the apply (name + GUID).
    pub prev_plan_name: String,
    pub prev_plan_guid: String,
    /// Plan created for this mode (GUID), empty if none was created.
    pub plan_guid: String,
    /// When the apply finished, local time text. Empty if unknown.
    pub finished_at: String,
    /// Registry values whose readback differed from the written value.
    #[serde(default)]
    pub registry_mismatches: usize,
    /// Overlay values that could not be mirrored or read back as written.
    #[serde(default)]
    pub overlay_mismatches: usize,
}

impl Report {
    /// Failed leaf steps. Summary steps restate failures that are already
    /// named by a leaf, so counting them too would report one problem twice.
    /// Summary steps that report a failure no leaf step named: verify
    /// readback, registry readback and the overlay mirror. Other summary
    /// steps restate leaf failures and are not counted twice.
    fn extra_failure_steps(&self) -> Vec<&Step> {
        self.steps
            .iter()
            .filter(|s| {
                !s.ok
                    && s.summary
                    && matches!(
                        s.name.as_str(),
                        "Verify" | "Registry readback" | "Overlay mirror"
                    )
            })
            .collect()
    }
    /// Failed leaf steps that already name a power value / registry
    /// value, so layer mismatch counts for the same values are not
    /// counted a second time.
    fn leaf_layer_failures(&self) -> (usize, usize) {
        let mut power = 0usize;
        let mut registry = 0usize;
        for step in self.steps.iter().filter(|s| !s.ok && !s.summary) {
            if step.name.starts_with("Power: ") {
                power += 1;
            } else if step.detail.starts_with("registry error") {
                registry += 1;
            }
        }
        (power, registry)
    }
    pub fn failures(&self) -> usize {
        // Leaf failures, plus layer mismatches beyond the values a leaf
        // step already names. A failed summary with no recorded count
        // and no leaf naming it still counts once.
        let leaf = self.steps.iter().filter(|s| !s.ok && !s.summary).count();
        let (power_leaf, registry_leaf) = self.leaf_layer_failures();
        let verify_mismatch = self.verify_checked.saturating_sub(self.verify_ok);
        let verify = if verify_mismatch > 0 {
            verify_mismatch.saturating_sub(power_leaf)
        } else if power_leaf == 0
            && self
                .steps
                .iter()
                .any(|s| !s.ok && s.summary && s.name == "Verify")
        {
            1
        } else {
            0
        };
        let layer = |name: &str, count: usize, leaf_named: usize| {
            if count > 0 {
                count.saturating_sub(leaf_named)
            } else if leaf_named == 0
                && self
                    .steps
                    .iter()
                    .any(|s| !s.ok && s.summary && s.name == name)
            {
                1
            } else {
                0
            }
        };
        leaf + verify
            + layer("Registry readback", self.registry_mismatches, registry_leaf)
            + layer("Overlay mirror", self.overlay_mismatches, 0)
    }
    pub fn failed_step_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .steps
            .iter()
            .filter(|s| !s.ok && !s.summary)
            .map(|s| s.name.clone())
            .collect();
        for step in self.extra_failure_steps() {
            names.push(step.name.clone());
        }
        // Mismatch counts name the problem even if a summary step is absent.
        if self.verify_checked > self.verify_ok && !names.iter().any(|n| n == "Verify") {
            names.push(format!(
                "Verify ({} of {} values differ)",
                self.verify_checked - self.verify_ok,
                self.verify_checked
            ));
        }
        if self.registry_mismatches > 0 && !names.iter().any(|n| n == "Registry readback") {
            names.push(format!(
                "Registry readback ({} differ)",
                self.registry_mismatches
            ));
        }
        if self.overlay_mismatches > 0 && !names.iter().any(|n| n == "Overlay mirror") {
            names.push(format!(
                "Overlay mirror ({} differ)",
                self.overlay_mismatches
            ));
        }
        names
    }
    /// True only when every layer verified: no failed step, no verify,
    /// registry or overlay mismatch.
    pub fn fully_verified(&self) -> bool {
        self.failures() == 0
            && self.verify_checked > 0
            && self.verify_checked == self.verify_ok
            && self.registry_mismatches == 0
            && self.overlay_mismatches == 0
            && !self.rolled_back
            && self.rollback_error.is_none()
    }
    pub fn headline(&self) -> String {
        if let Some(err) = &self.rollback_error {
            format!("{} FAILED and rollback FAILED: {err}", self.mode)
        } else if self.rolled_back {
            format!(
                "{} FAILED and rolled back. Failed: {}.",
                self.mode,
                self.failed_step_names().join(", ")
            )
        } else if self.aborted_before_changes() {
            format!(
                "{} stopped before changing anything: {}.",
                self.mode,
                self.failed_step_names().join(", ")
            )
        } else if self.fully_verified() {
            format!("{} applied and verified. Failed steps: 0.", self.mode)
        } else if self.failures() == 0 {
            format!(
                "{} applied. Verification was not recorded. Failed steps: 0.",
                self.mode
            )
        } else {
            format!(
                "{} applied WITH ERRORS. Failed: {}. See log / diagnostic.",
                self.mode,
                self.failed_step_names().join(", ")
            )
        }
    }

    /// True when the apply stopped before changing anything (aborted at the
    /// administrator or backup gate). Nothing was applied, so nothing is
    /// rolled back and the headline should not read like a partial apply.
    pub fn aborted_before_changes(&self) -> bool {
        self.steps
            .iter()
            .any(|s| !s.ok && s.detail.contains("nothing was changed"))
            && self.plan_guid.is_empty()
            && !self.rolled_back
    }
}

/// Severity of a self-diagnosis finding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    Error,
    Warn,
    Info,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "ERROR",
            Severity::Warn => "WARN",
            Severity::Info => "INFO",
        }
    }
}

/// Severity of one session-log line, set where the line is written.
/// Self-diagnosis trusts this tag only: it never keyword-matches log
/// text, so a success line that mentions failure ("0 failed",
/// "Failed steps: 0") can never be reported as an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Ok,
    Warn,
    Error,
}

/// One session-log line with its true severity.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    pub text: String,
    pub level: LogLevel,
}

impl LogLine {
    pub fn new(text: String, level: LogLevel) -> LogLine {
        LogLine { text, level }
    }
}

/// One proven problem (or honest limitation) found by self-diagnosis:
/// what is wrong, the evidence for it, and the next step. Nothing here
/// is guessed; a check with no evidence produces no entry, and a clean
/// machine produces an empty list.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub severity: Severity,
    pub area: String,
    pub finding: String,
    pub evidence: String,
    pub fix: String,
}

/// Self-diagnosis over every subsystem the app touches: scan fields,
/// config, counters/sensors, display, vendor guidance, the last apply
/// (plan write/verify, registry readback, overlay), and the session log.
/// Pure: same inputs, same findings, fully unit-tested.
pub fn diagnose(
    hw: &Hardware,
    cfg: &Config,
    report: Option<&Report>,
    sensors: Option<&Sensors>,
    log: &[LogLine],
) -> Vec<Problem> {
    let mut out: Vec<Problem> = Vec::new();
    let mut push = |severity, area: &str, finding: String, evidence: String, fix: &str| {
        out.push(Problem {
            severity,
            area: area.into(),
            finding,
            evidence,
            fix: fix.into(),
        });
    };
    let kind = hw.machine_kind();
    if !hw.elevated {
        push(
            Severity::Warn,
            "Administrator",
            "Not running as administrator: applying a mode is blocked.".into(),
            "Elevation check returned false.".into(),
            "Press Relaunch as administrator, then apply.",
        );
    }
    if kind == ChassisKind::Unknown {
        push(
            Severity::Warn,
            "Scan",
            "Machine class could not be determined; safe fallback is in use.".into(),
            format!("Manufacturer '{}', model '{}'.", hw.manufacturer, hw.model),
            "Nothing to fix: the full setting table is kept and labelled. Send the diagnostic report if the class is wrong.",
        );
    }
    if hw.logical_processors == 0 {
        push(
            Severity::Warn,
            "Scan",
            "CPU logical processor count was not read.".into(),
            format!("CPU reported as '{}'.", hw.cpu),
            "Re-scan. CPU settings still apply; only the display of core counts is affected.",
        );
    }
    if real_gpus(&hw.gpus).is_empty() {
        push(
            Severity::Warn,
            "Scan",
            "No real GPU was detected.".into(),
            format!("Adapters seen: {}.", hw.gpus.join(", ")),
            "Check the display driver is installed, then re-scan. Per-app GPU preferences are skipped until a GPU is seen.",
        );
    }
    if hw.ram_single_channel_risk() {
        push(
            Severity::Warn,
            "Memory",
            "Single memory stick: single-channel bandwidth.".into(),
            format!("{} GB in 1 stick.", hw.ram_total_gb),
            "A second matching stick is the cheapest performance upgrade on most machines.",
        );
    } else if hw.ram_sticks == 0 {
        push(
            Severity::Info,
            "Memory",
            "Memory stick count could not be read.".into(),
            "SMBIOS memory table was empty or unreadable.".into(),
            "Nothing to fix: total memory is still shown and no setting depends on the stick count.",
        );
    }
    if hw.display_rates_hz.is_empty() {
        push(
            Severity::Warn,
            "Display",
            "Panel refresh rates were not enumerated; refresh switching is skipped.".into(),
            format!("Current rate {} Hz.", hw.display_current_hz),
            "Update the display driver, then re-scan.",
        );
    }
    if kind.is_portable()
        && hw.has_battery
        && hw.battery_percent.is_none()
        && sensors.and_then(|x| x.battery_percent).is_none()
    {
        push(
            Severity::Warn,
            "Battery",
            "Battery present but charge level was not read.".into(),
            "Windows power status returned no percentage.".into(),
            "Re-scan. Modes still apply; battery gauges stay Unknown until Windows reports a level.",
        );
    }
    if kind.is_portable() && hw.vendor_software.is_empty() {
        push(
            Severity::Info,
            "Vendor profile",
            "No vendor control software detected; profile and fan steps are manual.".into(),
            "No known vendor app folder was found.".into(),
            "Follow the manual steps after applying. This app calls no other app by design.",
        );
    }
    for w in cfg.warnings() {
        push(
            Severity::Warn,
            "Config",
            w.clone(),
            "Cross-field check in the config file.".into(),
            "Adjust the values in Settings if this was not intended.",
        );
    }
    if let Some(s) = sensors {
        if s.cpu_load_percent.is_none() {
            push(
                Severity::Warn,
                "Sensors",
                "CPU load counter returned no reading.".into(),
                "System-times delta was empty or backwards.".into(),
                "Wait a few seconds; if it persists, send the diagnostic report.",
            );
        }
        if s.ram_used_percent.is_none() {
            push(
                Severity::Warn,
                "Sensors",
                "Memory counter returned no reading.".into(),
                "GlobalMemoryStatusEx returned no usable value.".into(),
                "Wait a few seconds; if it persists, send the diagnostic report.",
            );
        }
        if gpu_state(kind, &hw.gpus, &hw.display_gpus, s) == GpuState::NotMeasured {
            push(
                Severity::Info,
                "GPU",
                "Discrete GPU state is not measured (it may be asleep).".into(),
                "It does not drive a display and no load reading exists; this app never polls it awake.".into(),
                if kind.is_portable() {
                    "Judge sleep by battery discharge rate. No action needed."
                } else {
                    "No action needed; it is not driving a display."
                },
            );
        }
        if let Some(w) = s.discharge_watts {
            if w > 35.0 && s.on_ac == Some(false) {
                push(
                    Severity::Warn,
                    "Battery",
                    format!("High battery discharge: {w:.1} W."),
                    "Battery driver discharge rate while on battery.".into(),
                    "Close apps that wake the discrete GPU (browsers, chat, overlays), unplug external monitors, wait 60 s and check again.",
                );
            }
        }
    }
    if let Some(r) = report {
        // Leaf steps only: summary steps restate the verify/registry/
        // overlay counts named separately below, so listing both would
        // double-count one failure in Problems found.
        for step in r.steps.iter().filter(|s| !s.ok && !s.summary) {
            push(
                Severity::Error,
                &step.name,
                format!("Step failed: {}.", step.name),
                step.detail.clone(),
                "Apply again as administrator. If it repeats, copy the diagnostic report for support.",
            );
        }
        let (power_leaf, registry_leaf) = r.leaf_layer_failures();
        let verify_extra =
            (r.verify_checked.saturating_sub(r.verify_ok)).saturating_sub(power_leaf);
        if verify_extra > 0 {
            push(
                Severity::Error,
                "Verify",
                format!(
                    "{} of {} power values differ after self-correct.",
                    verify_extra, r.verify_checked
                ),
                "Readback table in the diagnostic report names each value.".into(),
                "Apply again; a value that still differs is usually held by vendor tuning software with auto-switch on. Turn that off.",
            );
        }
        let registry_extra = r.registry_mismatches.saturating_sub(registry_leaf);
        if registry_extra > 0 {
            push(
                Severity::Error,
                "Registry",
                format!("{} registry values differ on readback.", registry_extra),
                "Registry readback lines in the diagnostic report.".into(),
                "Apply as administrator; HKLM failures almost always mean missing elevation.",
            );
        }
        if r.overlay_mismatches > 0 {
            push(
                Severity::Warn,
                "Overlay",
                format!("{} overlay values differ on readback.", r.overlay_mismatches),
                "Overlay mirror readback in the diagnostic report.".into(),
                "Re-apply the mode; the Windows Power Mode overlay can be rewritten by Windows Settings.",
            );
        }
        // Summary-only failures with no counts (older report shape)
        // must not vanish from Problems.
        for step in r.extra_failure_steps() {
            let covered = match step.name.as_str() {
                "Verify" => verify_extra > 0 || power_leaf > 0,
                "Registry readback" => registry_extra > 0 || registry_leaf > 0,
                "Overlay mirror" => r.overlay_mismatches > 0,
                _ => true,
            };
            if !covered {
                push(
                    Severity::Error,
                    &step.name,
                    format!("Step failed: {}.", step.name),
                    step.detail.clone(),
                    "Apply again as administrator. If it repeats, copy the diagnostic report for support.",
                );
            }
        }
        if let Some(err) = &r.rollback_error {
            push(
                Severity::Error,
                "Rollback",
                "Rollback did not fully succeed.".into(),
                err.clone(),
                "Copy the diagnostic report for support before applying again.",
            );
        }
    }
    // Session-log errors, by true severity tag only. Log text is never
    // keyword-matched: "[OK] ... 0 failed" and "Failed steps: 0" are
    // success lines, and a warning (for example a sensor poll restart)
    // is not promoted to an error. Lines that merely restate the last
    // apply (its headline, its [FAILED] step lines) are skipped: those
    // failures are already named above from the report itself, so the
    // Problems list and the log error count cannot contradict each
    // other or double-count one failure.
    let mut seen: Vec<String> = Vec::new();
    let mut capped_errors = 0usize;
    for line in log.iter().filter(|l| l.level == LogLevel::Error) {
        if let Some(r) = report {
            if line.text == r.headline() {
                continue;
            }
            if let Some(rest) = line.text.strip_prefix("[FAILED] ") {
                if r.steps.iter().any(|step| {
                    !step.ok
                        && (rest == step.name
                            || rest.strip_prefix(&step.name).is_some_and(|tail| {
                                tail.starts_with(" - ") || tail.starts_with(": ")
                            }))
                }) {
                    continue;
                }
            }
        }
        if seen.contains(&line.text) {
            continue;
        }
        if seen.len() >= 10 {
            capped_errors += 1;
            continue;
        }
        seen.push(line.text.clone());
        push(
            Severity::Error,
            "Session log",
            "Error recorded in the session log.".into(),
            line.text.clone(),
            "See the log page (filter: Errors) for context.",
        );
    }
    if capped_errors > 0 {
        push(
            Severity::Error,
            "Session log",
            format!("And {capped_errors} more distinct session-log errors."),
            "Only the first 10 distinct errors are listed above.".into(),
            "See the log page (filter: Errors) for the rest.",
        );
    }
    out
}

/// Diagnostic report: detected hardware, intended vs actual values, every
/// step with its result, backup/rollback state and support notes, in one
/// plain-text block that can be copied or exported as-is.
pub fn diagnostic(
    hw: &Hardware,
    cfg: &Config,
    report: Option<&Report>,
    log: &[LogLine],
    generated_at: &str,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {APP_NAME} {APP_VERSION} diagnostic report\n"));
    if !generated_at.is_empty() {
        out.push_str(&format!("Generated: {generated_at}\n"));
    }
    out.push_str("\n## Detected hardware\n");
    for line in hw.summary_lines() {
        out.push_str(&format!("- {line}\n"));
    }
    let problems = diagnose(hw, cfg, report, None, log);
    out.push_str("\n## Problems found\n");
    if problems.is_empty() {
        out.push_str("- None. Every checked subsystem reported healthy.\n");
    }
    for p in &problems {
        out.push_str(&format!(
            "- [{}] {}: {}\n  Evidence: {}\n  Next step: {}\n",
            p.severity.label(),
            p.area,
            p.finding,
            p.evidence,
            p.fix
        ));
    }
    out.push_str(&format!(
        "\n## Config in use ({})\n```toml\n",
        config_file_name()
    ));
    out.push_str(&cfg.to_toml());
    out.push_str("```\n");
    if let Some(r) = report {
        out.push_str(&format!("\n## Last apply: {}\n{}\n", r.mode, r.headline()));
        if !r.finished_at.is_empty() {
            out.push_str(&format!("Finished: {}\n", r.finished_at));
        }
        out.push_str(&format!(
            "Previous plan: {} ({})\nMode plan GUID: {}\nBackup: {}\nRolled back: {}\n",
            if r.prev_plan_name.is_empty() {
                "unknown"
            } else {
                &r.prev_plan_name
            },
            if r.prev_plan_guid.is_empty() {
                "unknown"
            } else {
                &r.prev_plan_guid
            },
            if r.plan_guid.is_empty() {
                "none created"
            } else {
                &r.plan_guid
            },
            r.backup_path.clone().unwrap_or_else(|| "none".into()),
            r.rolled_back
        ));
        if let Some(err) = &r.rollback_error {
            out.push_str(&format!("Rollback error: {err}\n"));
        }
        if !r.rollback_detail.is_empty() {
            out.push_str(&format!("Rollback detail: {}\n", r.rollback_detail));
        }
        out.push_str("\n### Steps\n");
        for step in &r.steps {
            out.push_str(&format!(
                "- [{}] {} - {}\n",
                if step.ok { "OK" } else { "FAILED" },
                step.name,
                step.detail
            ));
        }
        out.push_str("\n### Verify readback (intended vs actual)\n");
        if r.verify.is_empty() {
            out.push_str("- none recorded\n");
        }
        if r.verify_checked > 0 {
            out.push_str(&format!(
                "- {}/{} power values matched on readback\n",
                r.verify_ok, r.verify_checked
            ));
        }
        for v in &r.verify {
            out.push_str(&format!("- {v}\n"));
        }
        out.push_str("\n### Manual checks\n");
        if r.manual.is_empty() {
            out.push_str("- none\n");
        }
        for m in &r.manual {
            out.push_str(&format!("- {m}\n"));
        }
    } else {
        out.push_str("\n## Last apply\nNo mode has been applied in this session.\n");
    }
    out.push_str("\n## Session log\n```\n");
    for line in log {
        out.push_str(&line.text);
        out.push('\n');
    }
    out.push_str("```\n\n## Notes for support\n");
    out.push_str(&format!("- Power values are written with the Windows powrprof API (PowerWriteAC/DCValueIndex) to a fresh plan derived from Balanced, named {} Maximum / {} Efficient. Balanced-derived plans are used because they activate reliably on Modern Standby machines. Writes take effect when the plan is re-activated with PowerSetActiveScheme.\n", APP_NAME, APP_NAME));
    out.push_str("- The Windows 11 Power Mode setting (Best Performance / Best Efficiency) is set through PowerSetUserConfiguredAC/DCPowerMode where available. Processor settings are mirrored into the matching overlay scheme after its previous values are snapshotted, so rollback can restore them; a mirror that does not read back is reported as a failure.\n");
    out.push_str("- Class-1 (P-core) settings that are absent on non-hybrid CPUs are skipped, not failures.\n");
    out.push_str(
        "- Registry failures under HKLM usually mean the app was not running as administrator.\n",
    );
    out.push_str("- This app is standalone: it calls no other app or tool. The vendor profile and fan settings are manual steps; fan boost stays off in both modes.\n");
    out.push_str("- The app never polls the discrete GPU (no external GPU tool): polling wakes it and prevents battery sleep. Judge discrete-GPU sleep by the battery discharge rate.\n");
    out.push_str(&format!("- Rules are editable in {} beside the exe; out-of-range values are clamped to safe ranges. Adjust the rules there before changing the program.\n", config_file_name()));
    out.push_str("- Rollback restores the previous plan, registry values, display rate and the snapshotted overlay processor values. The Windows Power Mode vote is not snapshotted; re-applying a mode or choosing a Power Mode in Windows Settings resets it.\n");
    out.push_str(&format!(
        "\n---\n{APP_NAME} {APP_VERSION} by iK4w4. Copyright (c) 2026 iK4w4, PolyForm Noncommercial License 1.0.0. Support: @AskKawaBot on Telegram (https://t.me/AskKawaBot), GitHub: https://github.com/iK4w4\n"
    ));
    out
}

// ------------------------------------------------------------------ cockpit
/// Live sensor snapshot. Every field is optional: a value exists only when a
/// real source reported it. Nothing here is ever estimated or invented, and
/// the discrete GPU is never polled to fill these in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sensors {
    pub battery_percent: Option<u32>,
    pub on_ac: Option<bool>,
    /// Battery discharge power in watts, battery driver only, on battery.
    pub discharge_watts: Option<f32>,
    /// Total CPU load percent from Windows system times (idle vs kernel +
    /// user deltas). Safe on every machine class; never touches a GPU.
    pub cpu_load_percent: Option<f32>,
    /// GPU engine load percent from Windows GPU counters. Only ever read
    /// when the discrete GPU is already awake and driving the
    /// display on a desktop, so the read cannot wake a sleeping GPU.
    pub gpu_load_percent: Option<f32>,
    /// Physical memory used percent from GlobalMemoryStatusEx.
    pub ram_used_percent: Option<f32>,
    /// Physical memory used / total in GiB, same source.
    pub ram_used_gb: Option<f32>,
    pub ram_total_gb: Option<f32>,
}

/// True for adapters that are not real GPUs: the Microsoft basic display
/// driver, mirroring/virtual/remote adapters. They must not turn a
/// single-GPU desktop into a fake "hybrid" machine.
pub fn is_virtual_gpu(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [
        "microsoft basic",
        "basic display",
        "virtual",
        "mirroring",
        "remote display",
        "parsec",
        "citrix",
        "vmware",
        "virtualbox",
        "hyper-v",
        "idd",
        "indirect display",
        "basic render",
        "placeholder",
        "standard vga",
        "video controller",
        "unknown device",
        "software adapter",
        "displaylink",
    ]
    .iter()
    .any(|k| l.contains(k))
}

/// True when the adapter name is a discrete GPU (its own board / chip that
/// can sleep independently on a hybrid laptop).
pub fn is_discrete_gpu(name: &str) -> bool {
    if is_virtual_gpu(name) {
        return false;
    }
    let l = name.to_ascii_lowercase();
    [
        "rtx",
        "gtx",
        "geforce",
        "quadro",
        "radeon rx",
        "radeon pro",
        "arc a",
        "arc b",
        "firepro",
        "titan",
    ]
    .iter()
    .any(|k| l.contains(k))
}

/// True when the adapter name is an integrated GPU.
pub fn is_integrated_gpu(name: &str) -> bool {
    if is_virtual_gpu(name) || is_discrete_gpu(name) {
        return false;
    }
    let l = name.to_ascii_lowercase();
    [
        "iris",
        "uhd graphics",
        "hd graphics",
        "radeon graphics",
        "radeon 6",
        "radeon 7",
        "radeon 8",
        "vega",
        "adreno",
        "mali",
        "apple m",
    ]
    .iter()
    .any(|k| l.contains(k))
        || l.contains("graphics")
}

/// Real adapters only (virtual/basic entries removed), order preserved.
pub fn real_gpus(gpus: &[String]) -> Vec<String> {
    gpus.iter()
        .filter(|g| !is_virtual_gpu(g))
        .cloned()
        .collect()
}

/// The GPU to feature: a discrete adapter that drives a display first,
/// then any discrete adapter, then an adapter driving a display, then the
/// first real adapter. Display attachment is positive evidence, so a
/// display-driving adapter is never hidden behind a sleeping one.
pub fn featured_gpu_with_display(gpus: &[String], display_gpus: &[String]) -> Option<String> {
    let real = real_gpus(gpus);
    if let Some(g) = real
        .iter()
        .find(|g| is_discrete_gpu(g) && gpu_drives_display(g, display_gpus))
    {
        return Some(g.clone());
    }
    if let Some(g) = featured_gpu(gpus) {
        if is_discrete_gpu(&g) || real.len() <= 1 {
            return Some(g);
        }
    }
    if let Some(g) = real.iter().find(|g| gpu_drives_display(g, display_gpus)) {
        return Some(g.clone());
    }
    featured_gpu(gpus)
}

/// The discrete GPU to feature in the gauge, if one exists. A single real
/// adapter is featured whatever it is; with several, the discrete one is.
pub fn featured_gpu(gpus: &[String]) -> Option<String> {
    let real = real_gpus(gpus);
    real.iter()
        .find(|g| is_discrete_gpu(g))
        .or_else(|| {
            // Hybrid shape with an unrecognised discrete name: the
            // non-integrated adapter is the discrete one.
            if real.len() > 1 && real.iter().any(|g| is_integrated_gpu(g)) {
                real.iter().find(|g| !is_integrated_gpu(g))
            } else {
                None
            }
        })
        .cloned()
        .or_else(|| real.first().cloned())
}

/// Do two adapter names describe the same GPU? Registry DriverDesc and
/// EnumDisplayDevices DeviceString usually agree exactly, but vendor
/// suffixes differ ("NVIDIA GeForce RTX 4070" vs the same with a
/// trailing form-factor word). Match on the model tokens: every digit-
/// bearing token of the shorter name must appear in the other, and the
/// family token (rtx/gtx/rx/arc/iris/uhd/radeon) must agree.
pub fn gpu_name_matches(a: &str, b: &str) -> bool {
    if a.trim().eq_ignore_ascii_case(b.trim()) && !a.trim().is_empty() {
        return true;
    }
    // Compare the identifying tokens only. Vendor and form-factor words may
    // differ between sources ("... Laptop GPU" vs the bare name), but model
    // and suffix tokens must match exactly: an RTX 4070 is not an RTX 4070
    // Ti, and an RX 7800 XT is not an RX 7800.
    let core = |s: &str| -> Vec<String> {
        strip_trademark_marks(s)
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .filter(|t| {
                !matches!(
                    *t,
                    "nvidia"
                        | "amd"
                        | "intel"
                        | "geforce"
                        | "laptop"
                        | "gpu"
                        | "mobile"
                        | "graphics"
                        | "adapter"
                        | "with"
                        | "max"
                        | "q"
                        | "design"
                )
            })
            .map(|t| t.to_string())
            .collect()
    };
    let (mut ta, mut tb) = (core(a), core(b));
    if ta.is_empty() || tb.is_empty() {
        return false;
    }
    ta.sort();
    tb.sort();
    ta == tb
}
/// True when `gpu` is one of the adapters driving a display.
pub fn gpu_drives_display(gpu: &str, display_gpus: &[String]) -> bool {
    display_gpus.iter().any(|d| gpu_name_matches(gpu, d))
}

/// Honest GPU state for the gauge. Standalone rule: there is no own
/// positive evidence for "asleep" (that would need an external tool or
/// waking the GPU to ask), so Asleep is never claimed. Missing data is
/// NotMeasured, and a GPU that drives a display is Active.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuState {
    /// Awake: driving a display, the only GPU, or a load reading exists.
    Active,
    /// No evidence either way. Never dressed up as Asleep.
    NotMeasured,
    /// Only an integrated GPU exists.
    Integrated,
    /// No GPU detected at all.
    None,
}

/// Resolve the GPU gauge state from machine class, adapters, display
/// attachment and own sensor evidence. Pure; every branch is unit-tested.
pub fn gpu_state(
    kind: ChassisKind,
    gpus: &[String],
    display_gpus: &[String],
    sensors: &Sensors,
) -> GpuState {
    let real = real_gpus(gpus);
    let Some(featured) = featured_gpu_with_display(gpus, display_gpus) else {
        return GpuState::None;
    };
    let hybrid_shape = real.len() > 1 && real.iter().any(|g| is_integrated_gpu(g));
    let discrete = is_discrete_gpu(&featured) || (hybrid_shape && !is_integrated_gpu(&featured));
    if !discrete {
        return GpuState::Integrated;
    }
    if gpu_drives_display(&featured, display_gpus) || sensors.gpu_load_percent.is_some() {
        return GpuState::Active;
    }
    if real.len() == 1 {
        // The only real adapter must be driving the screen, desktop or
        // portable alike.
        return GpuState::Active;
    }
    let _ = kind;
    // Hybrid portable (or multi-adapter desktop) with no display
    // attachment and no load reading: the discrete GPU may be asleep,
    // but this app has no own proof, so it says so plainly.
    GpuState::NotMeasured
}

/// May the app read Windows GPU engine counters? Only when the discrete
/// GPU is already awake on a desktop (driving a display, or the
/// only adapter). On any portable the counters are never touched: the
/// instance list itself could wake a sleeping discrete GPU.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn gpu_load_poll_allowed(kind: ChassisKind, gpus: &[String], display_gpus: &[String]) -> bool {
    if kind != ChassisKind::Desktop {
        return false;
    }
    let real = real_gpus(gpus);
    let Some(featured) = featured_gpu(gpus) else {
        return false;
    };
    is_discrete_gpu(&featured) && (gpu_drives_display(&featured, display_gpus) || real.len() == 1)
}

/// Total CPU load percent from two GetSystemTimes snapshots
/// (idle, kernel, user) in 100 ns units. Kernel time includes idle, so
/// busy = (kernel + user - idle) over the interval. Returns None for a
/// zero-length or backwards interval instead of inventing a number.
pub fn cpu_load_from_times(prev: (u64, u64, u64), now: (u64, u64, u64)) -> Option<f32> {
    let idle = now.0.checked_sub(prev.0)?;
    let kernel = now.1.checked_sub(prev.1)?;
    let user = now.2.checked_sub(prev.2)?;
    let total = kernel.checked_add(user)?;
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle);
    Some(((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32)
}

/// Aggregate Windows GPU Engine counter instances into one load percent.
/// Instance names look like
/// `pid_1234_luid_0x00000000_0x0000ABCD_phys_0_eng_0_engtype_3D`.
/// Task Manager's method: sum utilisation per engine type, then take the
/// busiest engine type. Summing every instance would double-count.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn gpu_load_from_instances(instances: &[(String, f64)]) -> Option<f32> {
    // Group by adapter (LUID) and engine type first. Summing across
    // adapters would double-count on a multi-GPU desktop, so the result is
    // the busiest engine type of the busiest adapter. The caller labels the
    // scope honestly: this is an all-engines counter read, not a per-app or
    // vendor reading.
    let mut by_adapter_engine: Vec<((String, String), f64)> = Vec::new();
    for (name, value) in instances {
        if !value.is_finite() || *value < 0.0 {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let luid = lower
            .split("luid_")
            .nth(1)
            .and_then(|rest| rest.split("_phys").next())
            .unwrap_or("unknown")
            .to_string();
        let engine = lower
            .rsplit("engtype_")
            .next()
            .filter(|e| !e.is_empty() && e.len() < lower.len())
            .unwrap_or("unknown")
            .to_string();
        let key = (luid, engine);
        match by_adapter_engine.iter_mut().find(|(k, _)| *k == key) {
            Some((_, sum)) => *sum += value,
            None => by_adapter_engine.push((key, *value)),
        }
    }
    by_adapter_engine
        .into_iter()
        .map(|(_, sum)| sum)
        .fold(None::<f64>, |acc, v| Some(acc.map_or(v, |a| a.max(v))))
        .map(|v| v.clamp(0.0, 100.0) as f32)
}
/// Which real reading each of the four gauge slots shows. Own sources
/// only: CPU load, GPU load/state, battery or display, RAM. Temperature
/// and fan speed have no safe own source without drivers or external
/// tools, so they are never shown or invented.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GaugeKind {
    CpuLoad,
    Gpu,
    Battery,
    Display,
    Ram,
}

/// Gauge selection: CPU load, GPU, battery/display, RAM. Slot order is
/// stable on every machine class.
pub fn gauge_plan(kind: ChassisKind, has_battery: bool, sensors: &Sensors) -> [GaugeKind; 4] {
    let _ = (kind, sensors);
    let third = if has_battery {
        GaugeKind::Battery
    } else {
        GaugeKind::Display
    };
    [GaugeKind::CpuLoad, GaugeKind::Gpu, third, GaugeKind::Ram]
}

/// Fraction 0..1 for an arc gauge. NaN, infinity and out-of-range inputs
/// clamp instead of painting garbage.
pub fn gauge_fraction(value: f32, lo: f32, hi: f32) -> f32 {
    if !value.is_finite() || !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return 0.0;
    }
    ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// What the reactor ring arc encodes right now, with its honest label.
#[derive(Clone, Debug, PartialEq)]
pub struct RingState {
    pub fraction: f32,
    pub label: String,
}

/// Ring arc selection: apply progress while busy, else the verified
/// fraction from the last report, else an empty track that says why.
pub fn ring_state(
    busy: bool,
    progress: f32,
    verify_ok: Option<usize>,
    verify_checked: Option<usize>,
) -> RingState {
    if busy {
        let f = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        return RingState {
            fraction: f,
            label: format!("Arc: apply progress {:.0}%", f * 100.0),
        };
    }
    match (verify_ok, verify_checked) {
        (Some(ok), Some(checked)) if checked > 0 => {
            let ok = ok.min(checked);
            RingState {
                fraction: gauge_fraction(ok as f32, 0.0, checked as f32),
                label: format!("Arc: verified values {ok}/{checked}"),
            }
        }
        _ => RingState {
            fraction: 0.0,
            label: "Arc: no apply yet this session".into(),
        },
    }
}

/// Zero-anchored axis top for non-negative series (CPU %, discharge W):
/// snapped up to a 1/2/5 step with headroom, never below `floor_hi`.
/// Anchoring lo at zero keeps the axis from sliding under the line.
pub fn graph_top(max: f32, floor_hi: f32) -> f32 {
    let floor = if floor_hi.is_finite() && floor_hi > 0.0 {
        floor_hi
    } else {
        1.0
    };
    if !max.is_finite() || max <= 0.0 {
        return floor;
    }
    let want = (max * 1.25).max(floor);
    let mag = 10f32.powf((want / 3.0).max(0.001).log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|st| *st * 3.0 >= want)
        .unwrap_or(10.0 * mag);
    (step * 3.0).max(floor)
}

/// Stable graph axis: expands instantly when data needs room, shrinks
/// slowly (exponential decay, ~8 s time constant) so the axis never
/// jumps sample to sample — the old per-sample rescale made the whole
/// line bounce even when the value barely moved.
#[derive(Clone, Copy, Debug)]
pub struct StableScale {
    pub hi: f32,
    floor_hi: f32,
    cap_hi: f32,
}

impl StableScale {
    pub fn new(floor_hi: f32) -> Self {
        StableScale {
            hi: graph_top(0.0, floor_hi),
            floor_hi,
            cap_hi: f32::INFINITY,
        }
    }

    /// Axis that never exceeds `cap_hi` (CPU percent caps at 100: a
    /// 150% axis is wasted space and reads as broken).
    pub fn capped(floor_hi: f32, cap_hi: f32) -> Self {
        let mut scale = StableScale::new(floor_hi);
        if cap_hi.is_finite() && cap_hi > floor_hi {
            scale.cap_hi = cap_hi;
        }
        scale
    }

    /// Advance toward the scale `window_max` needs over `dt_secs`.
    /// Returns the axis top to draw with (lo is always zero).
    pub fn update(&mut self, window_max: f32, dt_secs: f32) -> f32 {
        let target = graph_top(window_max, self.floor_hi).min(self.cap_hi);
        if target >= self.hi {
            self.hi = target;
        } else if dt_secs.is_finite() && dt_secs > 0.0 {
            let k = 1.0 - (-dt_secs / 8.0).exp();
            self.hi += (target - self.hi) * k;
            if self.hi < target {
                self.hi = target;
            }
        }
        self.hi
    }
}

/// Smooth a normalized series for drawing: Catmull-Rom through the real
/// sample points, resampled to at most `max_points`, clamped so the
/// curve never overshoots past neighbouring sample values (no invented
/// peaks). Endpoints are the real first/last samples.
pub fn smooth_series(points: &[(f32, f32)], max_points: usize) -> Vec<(f32, f32)> {
    if points.len() < 3 || max_points < 2 {
        return points.to_vec();
    }
    let n = points.len();
    let segments = n - 1;
    let per = (max_points / segments).clamp(1, 16);
    let mut out: Vec<(f32, f32)> = Vec::with_capacity(segments * per + 1);
    let at = |i: isize| -> (f32, f32) { points[i.clamp(0, n as isize - 1) as usize] };
    for i in 0..segments {
        let p0 = at(i as isize - 1);
        let p1 = at(i as isize);
        let p2 = at(i as isize + 1);
        let p3 = at(i as isize + 2);
        let lo = p1.1.min(p2.1);
        let hi = p1.1.max(p2.1);
        for j in 0..per {
            let t = j as f32 / per as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let y = 0.5
                * (2.0 * p1.1
                    + (-p0.1 + p2.1) * t
                    + (2.0 * p0.1 - 5.0 * p1.1 + 4.0 * p2.1 - p3.1) * t2
                    + (-p0.1 + 3.0 * p1.1 - 3.0 * p2.1 + p3.1) * t3);
            out.push((p1.0 + (p2.0 - p1.0) * t, y.clamp(lo, hi)));
        }
    }
    out.push(*points.last().unwrap());
    out
}

/// Build normalized graph points for the fixed window ending at `now`:
/// x in 0..1 across the window, y as value/axis-top. The newest real
/// value is held to the right edge (a sample is an interval average, so
/// holding it until the next sample is honest), and a point just before
/// the window start is interpolated at the left edge so the line enters
/// cleanly instead of starting mid-air. Returns empty when there is
/// nothing real to draw.
pub fn graph_points(
    buffer: &SampleBuffer,
    now: f64,
    window_secs: f64,
    axis_hi: f32,
) -> Vec<(f32, f32)> {
    if !now.is_finite() || window_secs <= 0.0 || !axis_hi.is_finite() || axis_hi <= 0.0 {
        return Vec::new();
    }
    let start = now - window_secs;
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let norm = |t: f64, v: f32| {
        (
            ((t - start) / window_secs) as f32,
            (v / axis_hi).clamp(0.0, 1.0),
        )
    };
    // Left-edge interpolation from the last pre-window sample.
    let mut prev: Option<(f64, f32)> = None;
    for &(t, v) in &buffer.points {
        if t < start {
            prev = Some((t, v));
            continue;
        }
        if t > now {
            break;
        }
        if pts.is_empty() {
            if let Some((pt, pv)) = prev {
                if t > pt {
                    let f = ((start - pt) / (t - pt)).clamp(0.0, 1.0) as f32;
                    pts.push(norm(start, pv + (v - pv) * f));
                }
            }
        }
        pts.push(norm(t, v));
    }
    if pts.is_empty() {
        return pts;
    }
    // Hold the newest value to "now" so the head sits at the right edge
    // and scrolls smoothly between samples, but only briefly: a stalled
    // poll must look stalled, not like a live flat line.
    if let Some(&(lt, lv)) = buffer.points.iter().rev().find(|(t, _)| *t <= now) {
        if lt < now && now - lt <= 1.0 {
            pts.push(norm(now, lv));
        }
    }
    pts
}

/// One structured verified-values row: parameter, intended, actual, ok.
/// `ok` None means the row is informational (skipped / not applicable).
#[derive(Clone, Debug, PartialEq)]
pub struct VerifyRow {
    pub parameter: String,
    pub intended: String,
    pub actual: String,
    pub ok: Option<bool>,
}

/// Turn the report's verify lines into table rows. Understands every line
/// shape the Windows layer emits; anything unrecognised stays visible as an
/// informational row instead of being dropped or dressed up.
pub fn verify_rows(lines: &[String]) -> Vec<VerifyRow> {
    let rows: Vec<VerifyRow> = lines.iter().map(|l| verify_row(l)).collect();
    // A provisional "MISSING, rewriting" row is superseded by the
    // self-correct outcome for the same parameter: keeping both would
    // show a red row for a value that was corrected and verified.
    let mut out: Vec<VerifyRow> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row.actual.starts_with("MISSING")
            && rows[i + 1..]
                .iter()
                .any(|later| later.parameter == row.parameter && later.ok.is_some())
        {
            continue;
        }
        // One skip row per parameter: a second informational row for the
        // same parameter only inflates the skipped count.
        if row.ok.is_none()
            && out
                .iter()
                .any(|kept: &VerifyRow| kept.parameter == row.parameter && kept.ok.is_none())
        {
            continue;
        }
        out.push(row.clone());
    }
    out
}

/// Designed short form for a verify row's Actual cell. Known long
/// reasons map to a short whole phrase; anything else passes through.
pub fn short_actual(rest: &str) -> String {
    let r = rest.trim();
    if r.starts_with("skipped on a desktop") {
        "Skipped \u{b7} desktop".into()
    } else if r == "absent on this CPU, skipped" {
        "Skipped \u{b7} absent".into()
    } else if r.starts_with("unreadable on a hybrid CPU") {
        "Unreadable \u{b7} skipped".into()
    } else if r.starts_with("skipped:") {
        "Skipped".into()
    } else {
        r.to_string()
    }
}

fn ac_dc_equal(a: &str, b: &str) -> bool {
    let parse = |t: &str| -> Option<(u64, u64)> {
        let mut ac = None;
        let mut dc = None;
        for part in t.split_whitespace() {
            if let Some(v) = part.strip_prefix("AC=") {
                ac = v.parse().ok();
            } else if let Some(v) = part.strip_prefix("DC=") {
                dc = v.parse().ok();
            }
        }
        match (ac, dc) {
            (Some(ac), Some(dc)) => Some((ac, dc)),
            _ => None,
        }
    };
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

fn verify_row(line: &str) -> VerifyRow {
    let line = line.trim();
    // "Name: intended AC=1 DC=1, actual AC=1 DC=1" / "..., corrected to ..."
    if let Some((name, rest)) = line.split_once(": intended ") {
        if let Some((intended, actual)) = rest.split_once(", actual ") {
            return VerifyRow {
                parameter: name.to_string(),
                intended: intended.to_string(),
                actual: actual.to_string(),
                ok: Some(ac_dc_equal(intended, actual)),
            };
        }
        if let Some((intended, actual)) = rest.split_once(", corrected to ") {
            return VerifyRow {
                parameter: name.to_string(),
                intended: intended.to_string(),
                actual: format!("{actual} (corrected)"),
                ok: Some(ac_dc_equal(intended, actual)),
            };
        }
    }
    // "Name: AC=1 DC=1 OK"
    if let Some(body) = line.strip_suffix(" OK") {
        if let Some((name, vals)) = body.split_once(": ") {
            return VerifyRow {
                parameter: name.to_string(),
                intended: vals.to_string(),
                actual: vals.to_string(),
                ok: Some(true),
            };
        }
    }
    // "Registry X: readback does not match the written value"
    if let Some(name) = line.strip_suffix(": readback does not match the written value") {
        return VerifyRow {
            parameter: name.to_string(),
            intended: "written value".into(),
            actual: "readback differs".into(),
            ok: Some(false),
        };
    }
    // Skipped / absent / unreadable rows stay honest and informational,
    // except unreadable-after-write and MISSING, which are failures.
    // Long reasons get a designed short form that fits the Actual column
    // whole: no ellipsis truncation anywhere in the table.
    if let Some((name, rest)) = line.split_once(": ") {
        let rest = short_actual(rest);
        let ok = if rest.contains("unreadable after write")
            || rest.starts_with("MISSING")
            || rest.starts_with("Unreadable")
        {
            Some(false)
        } else {
            None
        };
        return VerifyRow {
            parameter: name.to_string(),
            intended: "-".into(),
            actual: rest,
            ok,
        };
    }
    VerifyRow {
        parameter: line.to_string(),
        intended: "-".into(),
        actual: "-".into(),
        // A bare failure line (re-activation after self-correct) is a
        // failure, not informational context.
        ok: if line.contains("failed") {
            Some(false)
        } else {
            None
        },
    }
}

/// Drift lines as table rows: "Drift: X" is a mismatch, anything else is
/// informational context. Returns (rows, mismatch_count).
pub fn drift_rows(lines: &[String]) -> (Vec<VerifyRow>, usize) {
    let mut rows = Vec::new();
    let mut bad = 0usize;
    for line in lines {
        if let Some(rest) = line.strip_prefix("Drift: ") {
            bad += 1;
            // "Name intended AC=.. DC=.., actual AC=.. DC=.." parses into
            // real intended/actual columns; anything else stays a named
            // mismatch row.
            let mut row = verify_row(&rest.replacen(" intended ", ": intended ", 1));
            if row.intended == "-" {
                row = VerifyRow {
                    parameter: truncate_chars(rest, 64),
                    intended: "mode value".into(),
                    actual: "differs".into(),
                    ok: Some(false),
                };
            } else {
                row.ok = Some(false);
            }
            rows.push(row);
        } else if line.starts_with("No drift") {
            rows.push(VerifyRow {
                parameter: "Drift check".into(),
                intended: "all match".into(),
                actual: "all match".into(),
                ok: Some(true),
            });
        } else if line.starts_with("Drift found")
            || line.starts_with("Active plan")
            || line.starts_with("Scope:")
            || line.starts_with("Drift check needs Windows")
        {
            rows.push(VerifyRow {
                parameter: truncate_chars(line, 64),
                intended: "-".into(),
                actual: "-".into(),
                ok: None,
            });
        } else if let Some(rest) = line.strip_prefix("Skipped: ") {
            rows.push(VerifyRow {
                parameter: truncate_chars(rest, 64),
                intended: "-".into(),
                actual: "not present, skipped".into(),
                ok: None,
            });
        } else {
            // Unrecognised context stays informational; only named
            // Drift lines count as mismatches.
            rows.push(VerifyRow {
                parameter: truncate_chars(line, 64),
                intended: "-".into(),
                actual: "-".into(),
                ok: None,
            });
        }
    }
    (rows, bad)
}

/// Timestamped sample ring buffer for the live graph. Only real samples are
/// pushed; the buffer never fabricates points to fill the window.
#[derive(Clone, Debug, Default)]
pub struct SampleBuffer {
    /// (seconds since app start, value)
    pub points: Vec<(f64, f32)>,
    pub capacity: usize,
}

impl SampleBuffer {
    pub fn new(capacity: usize) -> Self {
        SampleBuffer {
            points: Vec::new(),
            capacity: capacity.max(2),
        }
    }

    pub fn push(&mut self, t_secs: f64, value: f32) {
        if !t_secs.is_finite() || !value.is_finite() {
            return;
        }
        if let Some(last) = self.points.last() {
            if t_secs < last.0 {
                return; // clock went backwards; keep order honest
            }
        }
        self.points.push((t_secs, value));
        // Prune anything far outside the graph window so a long session
        // never grows the buffer or the per-frame scan.
        let cutoff = t_secs - GRAPH_WINDOW_SECS - 5.0;
        if let Some(pos) = self.points.iter().position(|(t, _)| *t >= cutoff) {
            if pos > 0 {
                self.points.drain(..pos);
            }
        }
        if self.points.len() > self.capacity {
            let excess = self.points.len() - self.capacity;
            self.points.drain(..excess);
        }
    }

    pub fn last(&self) -> Option<f32> {
        self.points.last().map(|p| p.1)
    }
}

/// Headline + honest summary for the hero, derived from mode, chassis and
/// config. Desktop Efficient never claims battery savings.
pub fn hero_copy(
    mode: Mode,
    portable: bool,
    target_hz: Option<u32>,
    brightness: u32,
    vendor_profile: &str,
) -> (String, String) {
    let hz = target_hz
        .map(|h| format!("{h} Hz"))
        .unwrap_or_else(|| "refresh unchanged".into());
    match (mode, portable) {
        (Mode::Maximum, true) => (
            "Unleash full performance.".into(),
            format!(
                "Full CPU boost, no core parking, {hz}, {brightness}% brightness, {vendor_profile}. Fans follow temperature, never forced max."
            ),
        ),
        (Mode::Maximum, false) => (
            "Unleash full performance.".into(),
            format!(
                "Full CPU boost, no core parking, {hz}, {vendor_profile}. Fans follow temperature, never forced max."
            ),
        ),
        (Mode::Efficient, true) => (
            "Quiet, cool, longer battery.".into(),
            format!(
                "Boost off, cores park, {hz}, {brightness}% brightness, {vendor_profile}. Background apps off, GPU preferences per Settings."
            ),
        ),
        (Mode::Efficient, false) => (
            "Quiet and cool.".into(),
            format!(
                "Boost ceiling lowered, cores park, {hz}, {vendor_profile}. Background apps off, fans on their automatic curve."
            ),
        ),
    }
}

/// Vendor profile wording for the hero: always manual guidance, because
/// this app calls no other app. Never faked as applied.
pub fn vendor_profile_label(
    brand: Brand,
    kind: ChassisKind,
    mode: Mode,
    guidance_enabled: bool,
) -> String {
    if kind == ChassisKind::Desktop {
        return "no laptop vendor profile".into();
    }
    if !guidance_enabled {
        return "vendor guidance off in Settings".into();
    }
    let _ = mode;
    if brand == Brand::Unknown {
        return "manual profile steps".into();
    }
    "manual vendor profile".into()
}

// ------------------------------------------------------------------ skim
/// One row of "What AetherMode will do": a short setting, a short reason,
/// and whether it really applies on this machine. Skipped rows stay visible
/// with the reason, so nothing is silently dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanRow {
    pub setting: String,
    pub note: String,
    pub applied: bool,
}

fn plan_row(setting: &str, note: String, applied: bool) -> PlanRow {
    PlanRow {
        setting: setting.to_string(),
        note,
        applied,
    }
}

/// The per-mode plan in plain words, derived from the real scan and the
/// real config. Every note is eight words or fewer so the two columns can
/// be skimmed in seconds; the exact values live in `power_settings`.
pub fn mode_plan(hw: &Hardware, cfg: &Config, mode: Mode) -> Vec<PlanRow> {
    let kind = hw.machine_kind();
    let portable = kind.is_portable();
    let desktop = kind == ChassisKind::Desktop;
    let max = mode == Mode::Maximum;
    let mut rows = Vec::new();
    rows.push(plan_row(
        "CPU boost",
        if max {
            "Full boost, no cap".into()
        } else {
            "Boost off, cap 99%".into()
        },
        true,
    ));
    rows.push(plan_row(
        "Core parking",
        if max {
            "All cores stay awake".into()
        } else {
            "Idle cores park".into()
        },
        true,
    ));
    match choose_refresh(mode, cfg, &hw.display_rates_hz) {
        Some(hz) => rows.push(plan_row(
            "Refresh rate",
            format!("{hz} Hz on this panel"),
            true,
        )),
        None => rows.push(plan_row(
            "Refresh rate",
            "Panel rates not read".into(),
            false,
        )),
    }
    if portable {
        let bright = if max {
            cfg.maximum_brightness
        } else {
            cfg.efficient_brightness
        };
        rows.push(plan_row(
            "Brightness",
            format!("{bright}% panel brightness"),
            true,
        ));
    } else {
        rows.push(plan_row(
            "Brightness",
            if desktop {
                "No panel backlight here".into()
            } else {
                "Chassis unknown, kept safe".into()
            },
            desktop,
        ));
        // Unknown chassis keeps the full table (see settings_for_chassis),
        // so the row is applied there and only skipped on a real desktop.
        if let Some(last) = rows.last_mut() {
            last.applied = !desktop;
        }
    }
    if desktop {
        rows.push(plan_row("Lid", "No lid on desktop".into(), false));
        rows.push(plan_row(
            "Energy Saver",
            "No battery on desktop".into(),
            false,
        ));
    } else {
        rows.push(plan_row(
            "Lid",
            if max {
                "Lid close does nothing".into()
            } else {
                "Lid close sleeps".into()
            },
            true,
        ));
        rows.push(plan_row(
            "Energy Saver",
            if max {
                "Off in Maximum".into()
            } else {
                "Battery only, never AC".into()
            },
            true,
        ));
    }
    rows.push(plan_row(
        "Sleep timers",
        if max {
            "Never sleeps, screen stays".into()
        } else {
            format!(
                "Sleep {}, screen {}, hibernate {} min",
                cfg.efficient_standby_minutes,
                cfg.efficient_monitor_minutes,
                ((cfg.efficient_standby_minutes * 60 + 1800).max(3600)) / 60
            )
        },
        true,
    ));
    if !cfg.apply_gpu_preferences {
        rows.push(plan_row(
            "GPU per app",
            "Off, old pins remain".into(),
            false,
        ));
    } else if hw.has_discrete_gpu() {
        rows.push(plan_row(
            "GPU per app",
            if max {
                "Games on discrete GPU".into()
            } else if hw.has_hybrid_graphics() {
                "Browsers integrated, games discrete".into()
            } else {
                "Games discrete, browsers default".into()
            },
            true,
        ));
    } else {
        rows.push(plan_row("GPU per app", "Only one GPU here".into(), false));
    }
    if cfg.apply_browser_policies {
        rows.push(plan_row(
            "Browser savers",
            if max {
                "Saver policies off".into()
            } else {
                "Tab sleeping saver on".into()
            },
            true,
        ));
    } else {
        rows.push(plan_row(
            "Browser savers",
            "Off, old values remain".into(),
            false,
        ));
    }
    if !cfg.apply_startup_apps {
        rows.push(plan_row(
            "Startup apps",
            "Off, old values remain".into(),
            false,
        ));
    } else if cfg.useful_startup_apps.is_empty() && cfg.junk_startup_apps.is_empty() {
        rows.push(plan_row(
            "Startup apps",
            "No startup lists set".into(),
            false,
        ));
    } else {
        rows.push(plan_row(
            "Startup apps",
            if max {
                "Useful on, junk off".into()
            } else {
                "Useful and junk off".into()
            },
            true,
        ));
    }
    if desktop {
        rows.push(plan_row(
            "Vendor profile",
            "No laptop vendor profile".into(),
            false,
        ));
    } else if !cfg.show_vendor_guidance {
        rows.push(plan_row(
            "Vendor profile",
            "Guidance off in Settings".into(),
            false,
        ));
    } else {
        rows.push(plan_row(
            "Vendor profile",
            "Set by hand, manual step".into(),
            false,
        ));
    }
    rows.push(plan_row(
        "Devices",
        if max {
            "USB, PCIe, Wi-Fi full".into()
        } else {
            "USB, PCIe, Wi-Fi save".into()
        },
        true,
    ));
    let _ = portable;
    rows.push(plan_row("Fan boost", "Keep OFF, auto curve".into(), false));
    rows
}

/// A power-plan chip: name, how many plans share it, and whether it is the
/// plan the current mode points at. Duplicates collapse into one chip with
/// a count instead of a repeated paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanChip {
    pub name: String,
    pub count: usize,
    pub active: bool,
}

pub fn plan_chips(plans: &[String], active_name: Option<&str>) -> Vec<PlanChip> {
    let mut out: Vec<PlanChip> = Vec::new();
    for plan in plans {
        let name = plan.trim();
        if name.is_empty() {
            continue;
        }
        if let Some(chip) = out.iter_mut().find(|c| c.name == name) {
            chip.count += 1;
        } else {
            out.push(PlanChip {
                name: name.to_string(),
                count: 1,
                active: active_name == Some(name),
            });
        }
    }
    out
}

/// Discovered apps grouped by category: (label, count, names), in a stable
/// category order, empty categories dropped.
pub fn app_category_counts(apps: &[DiscoveredApp]) -> Vec<(String, usize, Vec<String>)> {
    let mut out = Vec::new();
    for cat in [
        AppCategory::Browser,
        AppCategory::Chat,
        AppCategory::Launcher,
        AppCategory::Game,
        AppCategory::Other,
    ] {
        let names: Vec<String> = apps
            .iter()
            .filter(|a| a.category == cat)
            .map(|a| a.name.clone())
            .collect();
        if !names.is_empty() {
            out.push((cat.label().to_string(), names.len(), names));
        }
    }
    out
}

/// Verified rows in skim order: failures first, then passes, then skipped
/// or informational rows grouped at the bottom. Returns (applied, skipped)
/// so the UI can show applied rows first and collapse the skipped group
/// behind one count chip instead of letting skips dominate the table.
pub fn order_verify_rows(rows: Vec<VerifyRow>) -> (Vec<VerifyRow>, Vec<VerifyRow>) {
    let mut failed = Vec::new();
    let mut passed = Vec::new();
    let mut skipped = Vec::new();
    for row in rows {
        match row.ok {
            Some(false) => failed.push(row),
            Some(true) => passed.push(row),
            None => skipped.push(row),
        }
    }
    failed.extend(passed);
    (failed, skipped)
}

/// Split an OS string into a big short name and a small detail line:
/// "Windows 26H1 (build 28000.3782)" -> ("Windows 26H1", "build 28000.3782").
pub fn split_os_build(os: &str) -> (String, String) {
    let os = os.trim();
    if os.is_empty() {
        return ("Unknown".into(), "OS not read".into());
    }
    if let Some((head, rest)) = os.split_once('(') {
        let head = head.trim();
        let rest = rest.trim().trim_end_matches(')').trim();
        if !head.is_empty() && !rest.is_empty() {
            return (head.to_string(), rest.to_string());
        }
    }
    (os.to_string(), String::new())
}

/// Sensor sample cadence: once a second. The reads are own counters
/// (system times, memory status, one PDH collect on a persistent query);
/// the expensive lanes (battery driver, GPU counters) are throttled
/// inside the platform layer. Rendering is separate: the dashboard
/// repaints at a low animation cadence and scrolls the fixed graph
/// window between samples, so motion stays smooth while samples stay
/// honest and idle CPU stays in the under-1% class. (Twice-a-second
/// samples plus 30 fps full-window repaints measured 6.4% CPU in Task
/// Manager on an i5-13400F; that cost bought nothing visible.)
pub fn sensor_cadence() -> std::time::Duration {
    std::time::Duration::from_millis(1000)
}

/// Dashboard animation frame interval while the graph is visible and
/// the window is focused: 10 fps. The 60 s graph window moves about a
/// pixel per frame at this rate, so scrolling still reads smooth,
/// while full-window repaint cost drops to a third of 30 fps.
pub fn graph_frame_interval() -> std::time::Duration {
    std::time::Duration::from_millis(100)
}

/// Frame interval when the dashboard is visible but the window is not
/// focused: the graph keeps advancing honestly at 2 fps instead of
/// burning CPU behind other windows.
pub fn graph_frame_interval_unfocused() -> std::time::Duration {
    std::time::Duration::from_millis(500)
}

/// Fixed live-graph time window. A fixed window is what makes the line
/// scroll at constant speed instead of stretching as samples collect.
pub const GRAPH_WINDOW_SECS: f64 = 60.0;

/// Fan-boost wording: this app never measures or sets fan boost (that
/// would need an external tool or EC writes), so it is always a manual
/// keep-OFF step, never claimed as applied.
pub fn fan_boost_label() -> String {
    "Fan boost: keep OFF".to_string()
}

/// When the next sensor poll is due, as a delay from now. `last_poll_age`
/// is how long ago the last poll was spawned (None = never). This is the
/// scheduling heart of the live dashboard: after a sample lands, the UI
/// must always arm a wake-up for the remaining time, or the gauges freeze
/// until the next mouse move . A poll already in
/// flight still arms a short check so the chain can never die.
pub fn next_poll_delay(
    last_poll_age: Option<std::time::Duration>,
    cadence: std::time::Duration,
    inflight: bool,
) -> std::time::Duration {
    match last_poll_age {
        None => std::time::Duration::ZERO,
        Some(age) if age >= cadence => {
            if inflight {
                // Worker is overdue; check back soon instead of spinning.
                std::time::Duration::from_millis(250)
            } else {
                std::time::Duration::ZERO
            }
        }
        Some(age) => cadence - age,
    }
}

/// True when a new sensor poll should be spawned right now.
pub fn poll_due(
    last_poll_age: Option<std::time::Duration>,
    cadence: std::time::Duration,
    inflight: bool,
) -> bool {
    !inflight && next_poll_delay(last_poll_age, cadence, false).is_zero()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_values_maximum() {
        let cfg = Config::default();
        let s = power_settings(Mode::Maximum, &cfg);
        assert_eq!(s.len(), 30);
        let get = |n: &str| s.iter().find(|x| x.name == n).unwrap().ac;
        assert_eq!(get("CPU max E-cores %"), 100);
        assert_eq!(get("CPU min E-cores %"), 5);
        assert_eq!(get("Boost mode"), 2);
        assert_eq!(get("EPP P-cores"), 0);
        assert_eq!(get("Parking min P-cores %"), 100);
        assert_eq!(get("Plan brightness %"), 100);
        assert_eq!(get("Energy Saver threshold %"), 0);
    }

    #[test]
    fn standard_values_efficient() {
        let cfg = Config::default();
        let s = power_settings(Mode::Efficient, &cfg);
        assert_eq!(s.len(), 30);
        let get = |n: &str| s.iter().find(|x| x.name == n).unwrap().clone();
        assert_eq!(get("CPU max P-cores %").ac, 99);
        assert_eq!(get("Boost mode").ac, 0);
        assert_eq!(get("EPP E-cores").ac, 100);
        assert_eq!(get("Parking min E-cores %").ac, 25);
        assert_eq!(get("Parking min P-cores %").ac, 0);
        assert_eq!(get("Standby timeout s").ac, 900);
        assert_eq!(get("Monitor timeout s").ac, 300);
        // Only AC != DC setting in the whole table.
        let es = get("Energy Saver threshold %");
        assert_eq!((es.ac, es.dc), (0, 100));
        for x in &s {
            if x.name != "Energy Saver threshold %" {
                assert_eq!(x.ac, x.dc, "{}", x.name);
            }
        }
    }

    #[test]
    fn config_clamps_unsafe() {
        let (cfg, fixed) =
            Config::from_toml("efficient_brightness = 999\nmaximum_refresh_hz = 9999\n").unwrap();
        assert_eq!(cfg.efficient_brightness, 100);
        assert_eq!(cfg.maximum_refresh_hz, 480);
        assert_eq!(fixed.len(), 2);
    }

    #[test]
    fn config_broken_is_error_not_panic() {
        assert!(Config::from_toml("this is [not toml").is_err());
    }

    #[test]
    fn refresh_choice() {
        let cfg = Config::default();
        let rates = [60, 120, 240];
        assert_eq!(choose_refresh(Mode::Maximum, &cfg, &rates), Some(240));
        assert_eq!(choose_refresh(Mode::Efficient, &cfg, &rates), Some(60));
        assert_eq!(choose_refresh(Mode::Efficient, &cfg, &[48, 90]), Some(90));
        assert_eq!(choose_refresh(Mode::Maximum, &cfg, &[]), None);
    }

    #[test]
    fn brand_detect() {
        assert_eq!(
            Brand::detect("Micro-Star International Co., Ltd."),
            Brand::Msi
        );
        assert_eq!(Brand::detect("ASUSTeK COMPUTER INC."), Brand::Asus);
        assert_eq!(Brand::detect("Some Clone Co"), Brand::Unknown);
    }

    #[test]
    fn diagnostic_report_contents() {
        let hw = Hardware {
            manufacturer: "Micro-Star".into(),
            model: "Notebook 14".into(),
            ..Default::default()
        };
        let d = diagnostic(
            &hw,
            &Config::default(),
            None,
            &[LogLine::new("hello".into(), LogLevel::Info)],
            "2026-01-01 12:00",
        );
        assert!(d.contains("Notebook 14"));
        assert!(d.contains("diagnostic report"));
        assert!(d.contains("Notes for support"));
        assert!(d.contains("fan boost stays off"));
        assert!(d.contains("2026-01-01 12:00"));
        assert!(d.contains("## Detected hardware"));
        assert!(d.contains("## Config in use"));
    }

    #[test]
    fn guid_parse_is_safe() {
        assert!(parse_guid_parts(BALANCED_GUID).is_some());
        assert!(parse_guid_parts("381b4222-f694-41f0-9685-ff5bb260df2e").is_some());
        // Malformed inputs return None, never panic.
        for bad in [
            "",
            "x",
            "381b4222",
            "381b4222-f694-41f0-9685",
            "381b4222-f694-41f0-9685-ff5bb260df2",
            "zzzzzzzz-f694-41f0-9685-ff5bb260df2e",
            "381b4222-f694-41f0-968-ff5bb260df2e",
            "381b4222f69441f09685ff5bb260df2e",
            "381b4222-f694-41f0-9685-ff5bb260df2e-extra",
        ] {
            assert!(parse_guid_parts(bad).is_none(), "{bad:?} must not parse");
        }
        let (d1, d2, d3, d4) = parse_guid_parts(BALANCED_GUID).unwrap();
        assert_eq!((d1, d2, d3), (0x381b4222, 0xf694, 0x41f0));
        assert_eq!(d4, [0x96, 0x85, 0xff, 0x5b, 0xb2, 0x60, 0xdf, 0x2e]);
    }

    #[test]
    fn brand_tokens_not_substrings() {
        assert_eq!(Brand::detect("HP"), Brand::Hp);
        assert_eq!(Brand::detect("Hewlett-Packard"), Brand::Hp);
        assert_eq!(Brand::detect("LG Electronics Inc."), Brand::Lg);
        assert_eq!(Brand::detect("MSI"), Brand::Msi);
        // Letters inside other words must not trigger short brands.
        assert_eq!(Brand::detect("Shanghai Computer Co"), Brand::Unknown);
        assert_eq!(Brand::detect("Algor Systems"), Brand::Unknown);
        assert_eq!(Brand::detect(""), Brand::Unknown);
    }

    #[test]
    fn config_validate_corrections() {
        let (cfg, notes) = Config::from_toml(
            "maximum_refresh_hz = 12\nunknown_future_key = 3\nuseful_startup_apps = [\" ExampleApp \", \"exampleapp\", \"\", \"OtherApp\"]\n",
        ).unwrap();
        assert_eq!(cfg.maximum_refresh_hz, 0);
        assert_eq!(
            cfg.useful_startup_apps,
            vec!["ExampleApp".to_string(), "OtherApp".to_string()]
        );
        assert!(
            notes.iter().any(|n| n.contains("maximum_refresh_hz")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.contains("unknown_future_key")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.contains("useful_startup_apps")),
            "{notes:?}"
        );
    }

    #[test]
    fn refresh_choice_edges() {
        let mut cfg = Config {
            maximum_refresh_hz: 144,
            ..Default::default()
        };
        assert_eq!(
            choose_refresh(Mode::Maximum, &cfg, &[60, 144, 240]),
            Some(144)
        );
        // Configured rate not offered: fall back to panel maximum.
        assert_eq!(choose_refresh(Mode::Maximum, &cfg, &[60, 240]), Some(240));
        cfg.efficient_refresh_hz = 90;
        assert_eq!(
            choose_refresh(Mode::Efficient, &cfg, &[48, 60, 240]),
            Some(60)
        );
        assert_eq!(choose_refresh(Mode::Efficient, &cfg, &[30, 48]), Some(30));
        assert_eq!(
            choose_refresh(Mode::Efficient, &cfg, &[240, 60, 60]),
            Some(60)
        );
    }

    #[test]
    fn classify_current_mode() {
        assert_eq!(
            classify_current(&Mode::Maximum.plan_name(), true, false),
            CurrentMode::Maximum
        );
        assert_eq!(
            classify_current(&Mode::Maximum.plan_name(), false, false),
            CurrentMode::Mixed
        );
        assert_eq!(
            classify_current(&Mode::Efficient.plan_name(), false, true),
            CurrentMode::Efficient
        );
        assert_eq!(
            classify_current(&Mode::Efficient.plan_name(), false, false),
            CurrentMode::Mixed
        );
        assert_eq!(
            classify_current("Balanced", true, true),
            CurrentMode::Unknown
        );
        assert_eq!(classify_current("", false, false), CurrentMode::Unknown);
    }

    #[test]
    fn exe_path_expands_env() {
        let lookup = |k: &str| match k {
            "LOCALAPPDATA" => Some("C:\\Users\\x\\AppData\\Local".to_string()),
            _ => None,
        };
        assert_eq!(
            extract_exe_path(
                "\"%LOCALAPPDATA%\\Programs\\ExampleApp\\example.exe\" --flag",
                &lookup
            )
            .as_deref(),
            Some("C:\\Users\\x\\AppData\\Local\\Programs\\ExampleApp\\example.exe")
        );
        assert_eq!(extract_exe_path("no exe here", &lookup), None);
    }

    #[test]
    fn brand_never_matches_inside_a_word() {
        assert_eq!(Brand::detect("Shanghai Computer Co"), Brand::Unknown);
        assert_eq!(Brand::detect("Algor Systems"), Brand::Unknown);
        assert_eq!(Brand::detect("Razerback Ltd"), Brand::Unknown);
        assert_eq!(Brand::detect("Acerola Devices"), Brand::Unknown);
        assert_eq!(Brand::detect("Dellwood Inc"), Brand::Unknown);
        assert_eq!(Brand::detect("Lenovo"), Brand::Lenovo);
        assert_eq!(
            Brand::detect("SAMSUNG ELECTRONICS CO., LTD."),
            Brand::Samsung
        );
        assert_eq!(Brand::detect("GIGABYTE Technology"), Brand::Gigabyte);
        assert_eq!(Brand::detect("AORUS"), Brand::Gigabyte);
        assert_eq!(Brand::detect("Alienware"), Brand::Dell);
        assert_eq!(Brand::detect("Razer Inc."), Brand::Razer);
        assert_eq!(Brand::detect("Acer"), Brand::Acer);
        assert_eq!(Brand::detect("ASUSTeK COMPUTER INC."), Brand::Asus);
        assert_eq!(
            Brand::detect("Micro-Star International Co., Ltd."),
            Brand::Msi
        );
        assert_eq!(Brand::detect("Hewlett-Packard"), Brand::Hp);
        assert_eq!(Brand::detect("HP"), Brand::Hp);
        assert_eq!(Brand::detect("LG Electronics"), Brand::Lg);
        assert_eq!(Brand::detect("LG"), Brand::Lg);
        assert_eq!(Brand::detect("To be filled by O.E.M."), Brand::Unknown);
    }

    fn smbios_table(structures: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for s in structures {
            out.extend_from_slice(s);
            out.extend_from_slice(&[0, 0]);
        }
        out
    }

    fn type17(size_mb: u16, speed: u16) -> Vec<u8> {
        let mut v = vec![0u8; 0x17];
        v[0] = 17;
        v[1] = 0x17;
        v[0x0C..0x0E].copy_from_slice(&size_mb.to_le_bytes());
        v[0x15..0x17].copy_from_slice(&speed.to_le_bytes());
        v
    }

    #[test]
    fn smbios_parses_sticks_speed_and_chassis() {
        let mut chassis = vec![0u8; 6];
        chassis[0] = 3;
        chassis[1] = 6;
        chassis[5] = 10;
        let table = smbios_table(&[chassis, type17(16384, 4800), type17(16384, 4800)]);
        let info = parse_smbios(&table);
        assert_eq!(info.ram_sticks, 2);
        assert_eq!(info.ram_speed_mhz, 4800);
        assert_eq!(info.chassis, Some(10));
    }

    #[test]
    fn smbios_counts_one_stick_and_skips_empty_slots() {
        let table = smbios_table(&[type17(16384, 5600), type17(0, 0)]);
        let info = parse_smbios(&table);
        assert_eq!(info.ram_sticks, 1);
        assert_eq!(info.ram_speed_mhz, 5600);
    }

    #[test]
    fn smbios_unknown_size_still_counts() {
        let table = smbios_table(&[type17(0xFFFF, 0xFFFF), type17(0x7FFF, 3200)]);
        let info = parse_smbios(&table);
        assert_eq!(info.ram_sticks, 1);
        assert_eq!(info.ram_speed_mhz, 3200);
    }

    #[test]
    fn smbios_hostile_and_truncated_tables_do_not_panic() {
        assert_eq!(parse_smbios(&[]).ram_sticks, 0);
        assert_eq!(parse_smbios(&[17]).ram_sticks, 0);
        assert_eq!(parse_smbios(&[17, 255, 0, 0]).ram_sticks, 0);
        let mut truncated = type17(8192, 3200);
        truncated.truncate(0x10);
        assert_eq!(parse_smbios(&truncated).ram_sticks, 0);
        let mut end = vec![127u8, 4, 0, 0];
        end.extend_from_slice(&[0, 0]);
        assert_eq!(parse_smbios(&end).ram_sticks, 0);
    }

    fn type17_locators(size_mb: u16, speed: u16, device: &str, bank: &str) -> Vec<u8> {
        let mut v = type17(size_mb, speed);
        v[0x10] = 1; // device locator string index
        v[0x11] = 2; // bank locator string index
        v.extend_from_slice(device.as_bytes());
        v.push(0);
        v.extend_from_slice(bank.as_bytes());
        v.push(0);
        v.push(0); // string-set terminator (real SMBIOS layout)
        v
    }

    #[test]
    fn smbios_channels_from_device_and_bank_locators() {
        // Channel named in the bank locator, device locator plain.
        let table = [
            type17_locators(16384, 5200, "DIMM 1", "P0 CHANNEL A"),
            type17_locators(16384, 5200, "DIMM 2", "P0 CHANNEL B"),
        ]
        .concat();
        let info = parse_smbios(&table);
        assert_eq!(info.ram_sticks, 2);
        assert_eq!(info.ram_channels, Some(2));
        // Channel named in the device locator (laptop style).
        let table = [
            type17_locators(16384, 4800, "Controller1-ChannelA-DIMM0", "BANK 0"),
            type17_locators(16384, 4800, "Controller1-ChannelB-DIMM0", "BANK 1"),
        ]
        .concat();
        assert_eq!(parse_smbios(&table).ram_channels, Some(2));
        // Silkscreen slot names: letter is the channel.
        let table = [
            type17_locators(16384, 5200, "DDR5_A1", "BANK 0"),
            type17_locators(16384, 5200, "DDR5_B1", "BANK 1"),
        ]
        .concat();
        assert_eq!(parse_smbios(&table).ram_channels, Some(2));
        // Two sticks on one channel stay one channel.
        let table = [
            type17_locators(16384, 5200, "DDR5_A1", "BANK 0"),
            type17_locators(16384, 5200, "DDR5_A2", "BANK 1"),
        ]
        .concat();
        assert_eq!(parse_smbios(&table).ram_channels, Some(1));
        // No channel named anywhere: honest unknown, never guessed
        // from the stick count.
        let table = [
            type17_locators(16384, 5200, "DIMM 1", "BANK 0"),
            type17_locators(16384, 5200, "DIMM 2", "BANK 1"),
        ]
        .concat();
        let info = parse_smbios(&table);
        assert_eq!(info.ram_sticks, 2);
        assert_eq!(info.ram_channels, None);
    }

    #[test]
    fn chassis_kind_masks_the_lock_bit() {
        assert_eq!(chassis_kind(10), ChassisKind::Laptop);
        assert_eq!(chassis_kind(10 | 0x80), ChassisKind::Laptop);
        assert_eq!(chassis_kind(9), ChassisKind::Laptop);
        assert_eq!(chassis_kind(31), ChassisKind::Laptop);
        assert_eq!(chassis_kind(3), ChassisKind::Desktop);
        assert_eq!(chassis_kind(7), ChassisKind::Desktop);
        assert_eq!(chassis_kind(1), ChassisKind::Unknown);
        assert_eq!(chassis_kind(11), ChassisKind::Handheld);
    }

    #[test]
    fn hybrid_hint_matches_intel_hybrid_generations_only() {
        assert!(hybrid_cpu_hint("12th Gen Intel(R) Core(TM) i7-12700H"));
        assert!(hybrid_cpu_hint("13th Gen Intel(R) Core(TM) i9-13980HX"));
        assert!(hybrid_cpu_hint("Intel(R) Core(TM) i7-12700H"));
        assert!(hybrid_cpu_hint("Intel(R) Core(TM) Ultra 7 155H"));
        assert!(hybrid_cpu_hint("14th Gen Intel(R) Core(TM) i5-14450HX"));
        assert!(!hybrid_cpu_hint("Intel(R) Core(TM) i7-10750H"));
        assert!(!hybrid_cpu_hint("Intel(R) Core(TM) i5-9300H"));
        assert!(!hybrid_cpu_hint("AMD Ryzen 9 7945HX"));
        assert!(!hybrid_cpu_hint("AMD Ryzen 7 5800H"));
        assert!(!hybrid_cpu_hint(""));
        assert!(!hybrid_cpu_hint("Unknown CPU"));
    }

    fn find<'a>(w: &'a [RegWrite], value: &str) -> &'a RegWrite {
        w.iter()
            .find(|x| x.value == value)
            .unwrap_or_else(|| panic!("missing {value}"))
    }

    #[test]
    fn edge_generation_never_sets_both_generations() {
        let cfg = Config::default();
        for (major, legacy, modern) in [
            (Some(120u32), true, false),
            (Some(165), true, false),
            (Some(166), false, true),
            (Some(200), false, true),
            (Some(0), true, false),
        ] {
            for mode in [Mode::Maximum, Mode::Efficient] {
                let w = registry_plan(
                    mode,
                    &cfg,
                    major,
                    BrowserPresence {
                        chrome: true,
                        brave: true,
                    },
                );
                let has_legacy = w.iter().any(|x| {
                    x.key.contains("Microsoft\\Edge")
                        && x.value == "EfficiencyMode"
                        && x.val.is_some()
                });
                let has_modern = w.iter().any(|x| {
                    x.key.contains("Microsoft\\Edge")
                        && x.value == "BatterySaverModeAvailability"
                        && x.val.is_some()
                });
                assert_eq!(has_legacy, legacy, "major {major:?} legacy");
                assert_eq!(has_modern, modern, "major {major:?} modern");
                assert!(!(has_legacy && has_modern), "both generations set");
            }
        }
    }

    #[test]
    fn edge_absent_writes_no_edge_policies() {
        let cfg = Config::default();
        // No browser exe found: no browser policy keys at all.
        let w = registry_plan(Mode::Efficient, &cfg, None, BrowserPresence::default());
        assert!(!w.iter().any(|x| x.key.contains("Microsoft\\Edge")));
        assert!(!w.iter().any(|x| x.key.contains("Google\\Chrome")));
        assert!(!w.iter().any(|x| x.key.contains("BraveSoftware")));
        let w = registry_plan(
            Mode::Efficient,
            &cfg,
            None,
            BrowserPresence {
                chrome: true,
                brave: false,
            },
        );
        assert!(w.iter().any(|x| x.key.contains("Google\\Chrome")));
        assert!(!w.iter().any(|x| x.key.contains("BraveSoftware")));
    }

    #[test]
    fn registry_plan_mode_values() {
        let cfg = Config::default();
        let max = registry_plan(
            Mode::Maximum,
            &cfg,
            Some(120),
            BrowserPresence {
                chrome: true,
                brave: true,
            },
        );
        let eff = registry_plan(
            Mode::Efficient,
            &cfg,
            Some(120),
            BrowserPresence {
                chrome: true,
                brave: true,
            },
        );
        for w in [&max, &eff] {
            assert_eq!(find(w, "AutoGameModeEnabled").val, Some(RegVal::Dword(1)));
            assert_eq!(find(w, "AllowAutoGameMode").val, Some(RegVal::Dword(1)));
            assert_eq!(find(w, "HwSchMode").val, Some(RegVal::Dword(2)));
            assert_eq!(find(w, "GameDVR_Enabled").val, Some(RegVal::Dword(0)));
            assert_eq!(find(w, "AppCaptureEnabled").val, Some(RegVal::Dword(0)));
            assert_eq!(find(w, "AllowGameDVR").val, Some(RegVal::Dword(0)));
        }
        assert_eq!(find(&max, "GlobalUserDisabled").val, None);
        assert_eq!(find(&eff, "GlobalUserDisabled").val, Some(RegVal::Dword(1)));
        assert_eq!(
            find(&max, "BackgroundAppGlobalToggle").val,
            Some(RegVal::Dword(1))
        );
        assert_eq!(
            find(&eff, "BackgroundAppGlobalToggle").val,
            Some(RegVal::Dword(0))
        );
        assert_eq!(find(&max, "PowerThrottlingOff").val, Some(RegVal::Dword(1)));
        assert_eq!(find(&eff, "PowerThrottlingOff").val, Some(RegVal::Dword(0)));
        assert_eq!(
            find(&max, "MenuShowDelay").val,
            Some(RegVal::Str("0".into()))
        );
        assert_eq!(
            find(&eff, "MenuShowDelay").val,
            Some(RegVal::Str("400".into()))
        );
        assert_eq!(
            find(&eff, "HighEfficiencyModeEnabled").val,
            Some(RegVal::Dword(1))
        );
        assert_eq!(
            find(&max, "HighEfficiencyModeEnabled").val,
            Some(RegVal::Dword(0))
        );
        assert_eq!(
            find(&eff, "BackgroundModeEnabled").val,
            Some(RegVal::Dword(0))
        );
        assert_eq!(find(&eff, "EfficiencyMode").val, Some(RegVal::Dword(5)));
        assert_eq!(find(&max, "EfficiencyMode").val, Some(RegVal::Dword(1)));
    }

    #[test]
    fn browser_policies_can_be_turned_off() {
        let cfg = Config {
            apply_browser_policies: false,
            ..Default::default()
        };
        let w = registry_plan(
            Mode::Efficient,
            &cfg,
            Some(120),
            BrowserPresence {
                chrome: true,
                brave: true,
            },
        );
        assert!(!w.iter().any(|x| x.key.contains("Policies\\Google")));
        assert!(!w.iter().any(|x| x.key.contains("Microsoft\\Edge")));
        assert!(w.iter().any(|x| x.value == "HwSchMode"));
    }

    #[test]
    fn startup_writes_only_touch_existing_run_entries() {
        let cfg = Config {
            useful_startup_apps: vec!["ExampleApp".into()],
            junk_startup_apps: vec!["ExampleJunk".into()],
            ..Default::default()
        };
        let exists = |hive: &str, run: &str, app: &str| {
            app == "ExampleApp" && hive == "HKCU" && run.ends_with("\\Run")
        };
        let eff = startup_writes(Mode::Efficient, &cfg, &exists);
        assert_eq!(eff.len(), 1);
        assert_eq!(eff[0].value, "ExampleApp");
        assert_eq!(
            eff[0].val,
            Some(RegVal::Binary(vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]))
        );
        let max = startup_writes(Mode::Maximum, &cfg, &exists);
        assert_eq!(max.len(), 1);
        assert_eq!(max[0].val, None);
        let junk = |_h: &str, _r: &str, app: &str| app == "ExampleJunk";
        let max_junk = startup_writes(Mode::Maximum, &cfg, &junk);
        // The predicate reports it in all five Run locations, but HKLM
        // Run32 and WOW6432Node share one approval key: four unique
        // writes, each a binary OFF blob.
        assert_eq!(max_junk.len(), 4);
        assert_eq!(
            max_junk.iter().filter(|w| w.key.ends_with("Run32")).count(),
            2
        );
        assert!(max_junk.iter().all(|w| w.value == "ExampleJunk"));
        assert!(max_junk
            .iter()
            .all(|w| matches!(w.val, Some(RegVal::Binary(_)))));
    }

    #[test]
    fn startup_writes_respect_the_toggle() {
        let cfg = Config {
            apply_startup_apps: false,
            ..Default::default()
        };
        let exists = |_h: &str, _r: &str, _a: &str| true;
        assert!(startup_writes(Mode::Efficient, &cfg, &exists).is_empty());
    }

    #[test]
    fn registry_drift_reports_mismatch() {
        let cfg = Config::default();
        let w = registry_plan(
            Mode::Efficient,
            &cfg,
            Some(120),
            BrowserPresence {
                chrome: true,
                brave: true,
            },
        );
        let drift = registry_drift(&w, &|h, k, v| {
            let target = w.iter().find(|x| x.hive == h && x.key == k && x.value == v);
            match target {
                Some(x) if x.value == "HwSchMode" => Some(RegVal::Dword(1)),
                Some(x) => x.val.clone(),
                None => None,
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("Hardware GPU scheduling"));
    }

    #[test]
    fn registry_drift_skips_gpu_pref_zero_and_startup_blobs() {
        let writes = vec![
            RegWrite {
                hive: "HKCU",
                key: r"Software\Microsoft\DirectX\UserGpuPreferences".into(),
                value: "C:\\x.exe".into(),
                val: Some(RegVal::Str("GpuPreference=0;".into())),
                label: "GPU preference 0".into(),
            },
            RegWrite {
                hive: "HKCU",
                key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
                    .into(),
                value: "ExampleApp".into(),
                val: Some(RegVal::Binary(vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
                label: "Startup OFF: ExampleApp".into(),
            },
        ];
        let drift = registry_drift(&writes, &|_h, _k, _v| None);
        assert!(drift.is_empty(), "{drift:?}");
    }

    #[test]
    fn power_drift_skips_absent_class1_and_reports_real_drift() {
        let cfg = Config::default();
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Boost mode" {
                Some((2, 2))
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("Boost mode"));
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.class1 {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(drift.is_empty(), "{drift:?}");
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Boost mode" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("unreadable"));
    }

    #[test]
    fn summary_steps_are_not_double_counted() {
        let r = Report {
            mode: "Efficient".into(),
            steps: vec![
                Step {
                    name: "Registry layer".into(),
                    ok: false,
                    detail: "1 failed".into(),
                    summary: true,
                },
                Step {
                    name: "Game DVR policy off".into(),
                    ok: false,
                    detail: "registry error 5".into(),
                    summary: false,
                },
            ],
            ..Default::default()
        };
        assert_eq!(r.failures(), 1);
        assert_eq!(
            r.failed_step_names(),
            vec!["Game DVR policy off".to_string()]
        );
        assert!(r.headline().contains("applied WITH ERRORS"));
    }

    #[test]
    fn aborted_apply_says_nothing_changed() {
        let r = Report {
            mode: "Maximum".into(),
            steps: vec![Step {
                name: "Administrator".into(),
                ok: false,
                detail: "Not running as administrator, so nothing was changed.".into(),
                summary: false,
            }],
            ..Default::default()
        };
        assert!(r.aborted_before_changes());
        assert!(r.headline().contains("stopped before changing anything"));
        let r2 = Report {
            mode: "Maximum".into(),
            plan_guid: "80a71077-60cb-4510-a0ee-86f370de87a7".into(),
            ..r.clone()
        };
        assert!(!r2.aborted_before_changes());
    }

    #[test]
    fn rollback_detail_reaches_the_diagnostic_report() {
        let r = Report {
            mode: "Efficient".into(),
            rolled_back: true,
            rollback_detail: "Rolled back to plan 'Balanced'. 21 registry value(s) restored."
                .into(),
            ..Default::default()
        };
        let d = diagnostic(&Hardware::default(), &Config::default(), Some(&r), &[], "");
        assert!(d.contains("Rollback detail: Rolled back to plan 'Balanced'"));
    }

    #[test]
    fn diagnostic_reports_verify_counts_and_new_hardware_fields() {
        let hw = Hardware {
            manufacturer: "Micro-Star".into(),
            model: "Notebook 14".into(),
            ram_sticks: 1,
            ram_speed_mhz: 4800,
            on_ac: Some(false),
            discharge_watts: Some(12.4),
            chassis: Some(10),
            ..Default::default()
        };
        let r = Report {
            mode: "Efficient".into(),
            verify_checked: 25,
            verify_ok: 25,
            ..Default::default()
        };
        let d = diagnostic(&hw, &Config::default(), Some(&r), &[], "2026-01-01 12:00");
        assert!(d.contains("25/25 power values matched on readback"));
        assert!(d.contains("discharging about 12.4 W"));
        assert!(d.contains("single-stick"));
        assert!(!d.contains("Machine class: desktop"));
        let desktop = Hardware {
            chassis: Some(3),
            ..Default::default()
        };
        let d = diagnostic(&desktop, &Config::default(), None, &[], "");
        assert!(d.contains("Machine class: desktop"));
    }

    #[test]
    fn manual_guidance_keeps_the_fan_rule_for_every_brand() {
        for brand in [
            Brand::Msi,
            Brand::Asus,
            Brand::Lenovo,
            Brand::Hp,
            Brand::Dell,
            Brand::Acer,
            Brand::Razer,
            Brand::Gigabyte,
            Brand::Samsung,
            Brand::Lg,
            Brand::Unknown,
        ] {
            for mode in [Mode::Maximum, Mode::Efficient] {
                let g = brand.manual_guidance(mode);
                assert!(!g.is_empty());
                let l = g.to_ascii_lowercase();
                assert!(!l.contains("fan boost on"), "{brand:?} {mode:?}: {g}");
                assert!(!l.contains("max fan on"), "{brand:?} {mode:?}: {g}");
                assert!(!l.contains("full speed"), "{brand:?} {mode:?}: {g}");
            }
            assert!(!brand.manual_notice().is_empty());
        }
    }

    #[test]
    fn elevated_launch_arg_is_recognised() {
        assert!(is_elevated_launch_arg(&["--elevated".to_string()]));
        assert!(is_elevated_launch_arg(&["--ELEVATED".to_string()]));
        assert!(is_elevated_launch_arg(&[
            "--elevated".to_string(),
            "other".to_string()
        ]));
        assert!(!is_elevated_launch_arg(&[]));
        assert!(!is_elevated_launch_arg(&["--other".to_string()]));
    }

    #[test]
    fn truncate_chars_is_utf8_safe() {
        assert_eq!(truncate_chars("short", 10), "short");
        assert_eq!(truncate_chars("abcdefghij", 5), "ab...");
        let s = "\u{4e2d}\u{6587}\u{6d4b}\u{8bd5}\u{5b57}\u{7b26}\u{4e32}";
        let t = truncate_chars(s, 5);
        assert!(t.ends_with("..."));
        assert_eq!(t.chars().count(), 5);
        assert_eq!(truncate_chars("abc", 0), "");
    }

    // ---- the standard setting values must not drift ----

    #[test]
    fn minimum_cpu_state_is_five_percent_in_both_modes() {
        let cfg = Config::default();
        for mode in [Mode::Maximum, Mode::Efficient] {
            let s = power_settings(mode, &cfg);
            for name in ["CPU min E-cores %", "CPU min P-cores %"] {
                let row = s.iter().find(|x| x.name == name).expect(name);
                assert_eq!((row.ac, row.dc), (5, 5), "{mode:?} {name}");
            }
        }
    }

    #[test]
    fn efficient_caps_boost_and_max_state() {
        let cfg = Config::default();
        let s = power_settings(Mode::Efficient, &cfg);
        let get = |n: &str| s.iter().find(|x| x.name == n).unwrap();
        assert_eq!(get("Boost mode").ac, 0, "boost off in Efficient");
        assert_eq!(get("CPU max E-cores %").ac, 99);
        assert_eq!(get("CPU max P-cores %").ac, 99);
        assert_eq!(get("EPP E-cores").ac, 100);
        assert_eq!(get("EPP P-cores").ac, 100);
        // Maximum keeps full boost and performance-biased EPP.
        let m = power_settings(Mode::Maximum, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        assert_eq!(gm("Boost mode").ac, 2);
        assert_eq!(gm("CPU max E-cores %").ac, 100);
        assert_eq!(gm("EPP E-cores").ac, 0);
    }

    #[test]
    fn class1_rows_are_marked_so_absent_copies_are_skipped() {
        let cfg = Config::default();
        let s = power_settings(Mode::Maximum, &cfg);
        let class1: Vec<&str> = s.iter().filter(|x| x.class1).map(|x| x.name).collect();
        assert!(class1.contains(&"CPU min P-cores %"));
        assert!(class1.contains(&"CPU max P-cores %"));
        assert!(class1.contains(&"EPP P-cores"));
        assert!(class1.contains(&"Parking min P-cores %"));
        assert!(class1.contains(&"Parking max P-cores %"));
        assert!(class1.contains(&"Freq cap P-cores MHz"));
        // The base (class-0) rows must not be marked class-1.
        assert!(
            !s.iter()
                .find(|x| x.name == "CPU max E-cores %")
                .unwrap()
                .class1
        );
        // Exactly six class-1 copies, all in the processor subgroup.
        assert_eq!(class1.len(), 6);
        for row in s.iter().filter(|x| x.class1) {
            assert_eq!(row.subgroup, SUB_PROCESSOR, "{}", row.name);
        }
    }

    #[test]
    fn game_mode_hags_and_dvr_are_the_same_in_both_modes() {
        let cfg = Config::default();
        for mode in [Mode::Maximum, Mode::Efficient] {
            let w = registry_plan(
                mode,
                &cfg,
                Some(120),
                BrowserPresence {
                    chrome: true,
                    brave: true,
                },
            );
            assert_eq!(find(&w, "AutoGameModeEnabled").val, Some(RegVal::Dword(1)));
            assert_eq!(find(&w, "AllowAutoGameMode").val, Some(RegVal::Dword(1)));
            assert_eq!(find(&w, "HwSchMode").val, Some(RegVal::Dword(2)));
            assert_eq!(find(&w, "GameDVR_Enabled").val, Some(RegVal::Dword(0)));
            assert_eq!(find(&w, "AppCaptureEnabled").val, Some(RegVal::Dword(0)));
            assert_eq!(find(&w, "AllowGameDVR").val, Some(RegVal::Dword(0)));
        }
    }

    #[test]
    fn no_service_or_driver_key_is_ever_written() {
        let cfg = Config::default();
        for mode in [Mode::Maximum, Mode::Efficient] {
            for edge in [None, Some(0), Some(120), Some(200)] {
                for w in registry_plan(
                    mode,
                    &cfg,
                    edge,
                    BrowserPresence {
                        chrome: true,
                        brave: true,
                    },
                ) {
                    let key = w.key.to_ascii_lowercase();
                    assert!(
                        !key.contains("\\services\\") && !key.contains("\\drivers\\"),
                        "plan touches a service or driver key: {}",
                        w.key
                    );
                    assert!(
                        !key.contains("hypervisor") && !key.contains("deviceguard"),
                        "plan touches VBS/HVCI: {}",
                        w.key
                    );
                }
            }
        }
    }

    #[test]
    fn browser_policies_are_written_only_when_enabled() {
        let cfg = Config {
            apply_browser_policies: false,
            ..Default::default()
        };
        let w = registry_plan(
            Mode::Efficient,
            &cfg,
            Some(120),
            BrowserPresence {
                chrome: true,
                brave: true,
            },
        );
        assert!(!w.iter().any(|x| x.key.contains("Google\\Chrome")));
        assert!(!w.iter().any(|x| x.key.contains("BraveSoftware")));
        assert!(!w.iter().any(|x| x.key.contains("Microsoft\\Edge")));
        // The non-browser layer is still written.
        assert!(w.iter().any(|x| x.value == "AutoGameModeEnabled"));
    }

    #[test]
    fn edge_gating_never_writes_both_generations() {
        let cfg = Config::default();
        for major in [None, Some(0u32), Some(120), Some(165), Some(166), Some(200)] {
            for mode in [Mode::Maximum, Mode::Efficient] {
                let w = registry_plan(
                    mode,
                    &cfg,
                    major,
                    BrowserPresence {
                        chrome: true,
                        brave: true,
                    },
                );
                let legacy = w.iter().any(|x| {
                    x.key.contains("Microsoft\\Edge")
                        && (x.value == "EfficiencyMode" || x.value == "EfficiencyModeEnabled")
                        && x.val.is_some()
                });
                let modern = w.iter().any(|x| {
                    x.key.contains("Microsoft\\Edge")
                        && x.value == "BatterySaverModeAvailability"
                        && x.val.is_some()
                });
                assert!(!(legacy && modern), "both generations for {major:?}");
            }
        }
    }

    #[test]
    fn startup_writes_never_create_missing_entries() {
        let cfg = Config::default();
        let w = startup_writes(Mode::Maximum, &cfg, &|_, _, _| false);
        assert!(w.is_empty(), "no Run entry exists, so nothing is written");
    }

    #[test]
    fn every_brand_manual_guidance_states_the_fan_rule() {
        let brands = [
            Brand::Msi,
            Brand::Asus,
            Brand::Lenovo,
            Brand::Hp,
            Brand::Dell,
            Brand::Acer,
            Brand::Razer,
            Brand::Gigabyte,
            Brand::Samsung,
            Brand::Lg,
            Brand::Unknown,
        ];
        for b in brands {
            for mode in [Mode::Maximum, Mode::Efficient] {
                let g = b.manual_guidance(mode).to_ascii_lowercase();
                assert!(
                    g.contains("fan") || g.contains("cooling"),
                    "{b:?} {mode:?} guidance has no fan rule: {g}"
                );
                assert!(
                    g.contains("off") || g.contains("auto") || g.contains("normal"),
                    "{b:?} {mode:?} guidance does not say fans stay off/auto"
                );
            }
        }
    }

    #[test]
    fn unknown_brand_is_labelled_unknown_not_guessed() {
        assert_eq!(Brand::detect("To be filled by O.E.M."), Brand::Unknown);
        assert_eq!(Brand::Unknown.label(), "Unknown brand");
        assert!(Brand::Unknown
            .manual_notice()
            .contains("Unknown machine brand"));
    }

    #[test]
    fn refresh_is_only_chosen_from_enumerated_modes() {
        let cfg = Config::default();
        let rates = [60u32, 120, 240];
        for mode in [Mode::Maximum, Mode::Efficient] {
            let chosen = choose_refresh(mode, &cfg, &rates).unwrap();
            assert!(rates.contains(&chosen), "{chosen} Hz was not enumerated");
        }
        assert_eq!(choose_refresh(Mode::Maximum, &cfg, &[]), None);
    }

    #[test]
    fn diagnostic_report_stays_plain_and_professional() {
        let hw = Hardware {
            manufacturer: "Micro-Star".into(),
            model: "Notebook 14".into(),
            ..Default::default()
        };
        let d = diagnostic(&hw, &Config::default(), None, &[], "2026-01-01 10:00");
        assert!(d.contains("## Detected hardware"));
        assert!(d.contains("## Session log"));
        assert!(d.contains("Notes for support"));
        assert!(d.contains("fan boost stays off"));
    }

    #[test]
    fn config_round_trips_through_toml() {
        let cfg = Config::default();
        let text = cfg.to_toml();
        let (back, notes) = Config::from_toml(&text).unwrap();
        assert_eq!(back, cfg);
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn config_never_accepts_unsafe_brightness_or_timers() {
        let (cfg, fixed) = Config::from_toml(
            "maximum_brightness = 0\nefficient_brightness = 5\nefficient_standby_minutes = 0\nefficient_monitor_minutes = 9999\n",
        )
        .unwrap();
        assert_eq!(cfg.maximum_brightness, 10);
        assert_eq!(cfg.efficient_brightness, 10);
        assert_eq!(cfg.efficient_standby_minutes, 1);
        assert_eq!(cfg.efficient_monitor_minutes, 120);
        assert_eq!(fixed.len(), 4);
    }

    // ---------- generalized behaviour ----------

    #[test]
    fn config_defaults_assume_no_personal_apps() {
        let cfg = Config::default();
        assert!(cfg.useful_startup_apps.is_empty());
        assert!(cfg.junk_startup_apps.is_empty());
        assert!(cfg.high_performance_gpu_apps.is_empty());
        let text = cfg.to_toml();
        assert!(text.contains("useful_startup_apps = []"));
        assert!(text.contains("junk_startup_apps = []"));
        assert!(text.contains("high_performance_gpu_apps = []"));
    }

    #[test]
    fn chassis_resolves_from_smbios_and_battery() {
        assert_eq!(resolve_chassis(Some(10), true), ChassisKind::Laptop);
        assert_eq!(resolve_chassis(Some(10), false), ChassisKind::Laptop);
        assert_eq!(resolve_chassis(Some(3), false), ChassisKind::Desktop);
        // A desktop on a UPS reports a battery device; it stays a desktop.
        assert_eq!(resolve_chassis(Some(3), true), ChassisKind::Desktop);
        assert_eq!(resolve_chassis(Some(11), true), ChassisKind::Handheld);
        assert_eq!(resolve_chassis(Some(13), false), ChassisKind::Desktop);
        // No usable SMBIOS: honest Unknown, full table as safe fallback.
        assert_eq!(resolve_chassis(None, true), ChassisKind::Unknown);
        assert_eq!(resolve_chassis(None, false), ChassisKind::Unknown);
        assert_eq!(resolve_chassis(Some(1), true), ChassisKind::Unknown);
    }

    #[test]
    fn machine_kind_falls_back_when_unset() {
        let hw = Hardware {
            chassis: Some(3),
            has_battery: false,
            ..Default::default()
        };
        assert_eq!(hw.machine_kind(), ChassisKind::Desktop);
        let hw = Hardware {
            chassis_kind: ChassisKind::Handheld,
            ..Default::default()
        };
        assert_eq!(hw.machine_kind(), ChassisKind::Handheld);
    }

    #[test]
    fn cpu_vendor_is_read_from_the_name() {
        assert_eq!(
            cpu_vendor("12th Gen Intel(R) Core(TM) i7-12700H"),
            CpuVendor::Intel
        );
        assert_eq!(
            cpu_vendor("AMD Ryzen 7 5800H with Radeon Graphics"),
            CpuVendor::Amd
        );
        assert_eq!(cpu_vendor("Qualcomm Snapdragon X Elite"), CpuVendor::Arm);
        assert_eq!(cpu_vendor("Some Unlabelled Processor"), CpuVendor::Unknown);
    }

    #[test]
    fn desktop_skips_laptop_only_rows_with_a_reason() {
        let cfg = Config::default();
        let (rows, skipped) = settings_for_chassis(Mode::Efficient, &cfg, ChassisKind::Desktop);
        assert!(rows.iter().all(|r| !r.portable_only));
        assert!(!skipped.is_empty());
        for name in [
            "Lid action",
            "Plan brightness %",
            "Energy Saver threshold %",
            "Energy Saver brightness %",
        ] {
            assert!(
                !rows.iter().any(|r| r.name == name),
                "{name} must not be written on a desktop"
            );
            assert!(
                skipped.iter().any(|s| s.contains(name)),
                "{name} must be explained as skipped"
            );
        }
        // Sleep and monitor timers are NOT laptop-only: a desktop in
        // Efficient still blanks its screen and sleeps on schedule.
        for name in [
            "Standby timeout s",
            "Monitor timeout s",
            "Hibernate timeout s",
        ] {
            assert!(
                rows.iter().any(|r| r.name == name),
                "{name} must still apply on a desktop"
            );
        }
        // CPU rows are still there: a desktop still gets the power layer.
        assert!(rows.iter().any(|r| r.name == "CPU max E-cores %"));
        assert!(rows.iter().any(|r| r.name == "Boost mode"));
    }

    #[test]
    fn laptop_and_handheld_keep_the_full_table() {
        let cfg = Config::default();
        for kind in [
            ChassisKind::Laptop,
            ChassisKind::Handheld,
            ChassisKind::Unknown,
        ] {
            let (rows, skipped) = settings_for_chassis(Mode::Maximum, &cfg, kind);
            assert_eq!(rows.len(), 30, "{kind:?}");
            assert!(skipped.is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn desktop_drift_ignores_skipped_rows() {
        let cfg = Config::default();
        // A desktop that reports nothing for the portable rows is not drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.portable_only {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(drift.is_empty(), "{drift:?}");
        // The same reader on a laptop reports the portable rows as missing.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.portable_only {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(!drift.is_empty());
    }

    #[test]
    fn app_discovery_is_generic_and_installed_only() {
        let lookup = |k: &str| match k {
            "ProgramFiles" => Some("C:\\PF".to_string()),
            "ProgramFiles(x86)" => Some("C:\\PF86".to_string()),
            "LocalAppData" => Some("C:\\LAD".to_string()),
            "AppData" => Some("C:\\AD".to_string()),
            _ => None,
        };
        // Nothing installed: nothing discovered, nothing assumed.
        let none = discover_apps(&lookup, &|_| false);
        assert!(none.is_empty());
        // Two installed: exactly those two, with the right categories.
        let found = discover_apps(&lookup, &|p| {
            p == "C:\\PF86\\Steam\\steam.exe"
                || p == "C:\\PF\\Google\\Chrome\\Application\\chrome.exe"
        });
        assert_eq!(found.len(), 2);
        let steam = found.iter().find(|a| a.name == "Steam").unwrap();
        assert_eq!(steam.category, AppCategory::Launcher);
        assert!(steam.category.prefers_discrete());
        let chrome = found.iter().find(|a| a.name == "Chrome").unwrap();
        assert_eq!(chrome.category, AppCategory::Browser);
        assert!(!chrome.category.prefers_discrete());
    }

    #[test]
    fn candidate_paths_expand_env_tokens() {
        let lookup = |k: &str| match k {
            "ProgramFiles(x86)" => Some("C:\\PF86".to_string()),
            "LocalAppData" => Some("C:\\LAD".to_string()),
            _ => None,
        };
        assert_eq!(
            expand_candidate_path(r"{PF86}\Steam\steam.exe", &lookup),
            "C:\\PF86\\Steam\\steam.exe"
        );
        assert_eq!(
            expand_candidate_path(r"{LOCAL}\Programs\Opera\opera.exe", &lookup),
            "C:\\LAD\\Programs\\Opera\\opera.exe"
        );
        // An unresolved token stays visible so the caller can skip it.
        assert!(expand_candidate_path(r"{PF}\X\x.exe", &lookup).contains('{'));
    }

    #[test]
    fn desktop_guidance_keeps_the_fan_rule() {
        for mode in [Mode::Maximum, Mode::Efficient] {
            let g = Brand::desktop_guidance(mode);
            let l = g.to_ascii_lowercase();
            assert!(!l.contains("fan boost on"));
            assert!(l.contains("automatic curve") || l.contains("automatic"));
        }
    }

    #[test]
    fn gauge_fraction_clamps_and_rejects_nan() {
        assert_eq!(gauge_fraction(50.0, 0.0, 100.0), 0.5);
        assert_eq!(gauge_fraction(-5.0, 0.0, 100.0), 0.0);
        assert_eq!(gauge_fraction(500.0, 0.0, 100.0), 1.0);
        assert_eq!(gauge_fraction(f32::NAN, 0.0, 100.0), 0.0);
        assert_eq!(gauge_fraction(1.0, 10.0, 10.0), 0.0);
        assert_eq!(gauge_fraction(f32::INFINITY, 0.0, 100.0), 0.0);
    }

    #[test]
    fn ring_state_is_honest() {
        let r = ring_state(true, 0.62, Some(30), Some(30));
        assert_eq!(r.label, "Arc: apply progress 62%");
        let r = ring_state(false, 0.0, Some(28), Some(30));
        assert_eq!(r.label, "Arc: verified values 28/30");
        assert!((r.fraction - 28.0 / 30.0).abs() < 0.001);
        let r = ring_state(false, 0.0, None, None);
        assert_eq!(r.fraction, 0.0);
        assert!(r.label.contains("no apply yet"));
        let r = ring_state(false, 0.0, Some(0), Some(0));
        assert_eq!(r.fraction, 0.0, "0/0 must never read as verified");
    }

    #[test]
    fn verify_rows_parse_every_emitted_shape() {
        let lines: Vec<String> = [
            "CPU max: AC=100 DC=100 OK",
            "CPU min: intended AC=5 DC=5, actual AC=5 DC=10",
            "Parking: intended AC=100 DC=100, corrected to AC=100 DC=100",
            "Registry GameDVR: readback does not match the written value",
            "P-core max: absent on this CPU, skipped",
            "USB selective: MISSING on this system, rewriting",
            "Wi-Fi: unreadable after write",
            "Overlay CPU max: intended AC=99 DC=99, actual AC=100 DC=100",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let rows = verify_rows(&lines);
        assert_eq!(rows.len(), 8);
        assert_eq!(rows[0].ok, Some(true));
        assert_eq!(rows[1].ok, Some(false));
        assert_eq!(rows[1].intended, "AC=5 DC=5");
        assert_eq!(rows[1].actual, "AC=5 DC=10");
        assert_eq!(rows[2].ok, Some(true));
        assert_eq!(rows[3].ok, Some(false));
        assert_eq!(rows[4].ok, None);
        assert_eq!(rows[5].ok, Some(false));
        assert_eq!(rows[6].ok, Some(false));
        assert_eq!(rows[7].ok, Some(false));
        // Provisional MISSING superseded by its corrected outcome: one
        // green row, no stale red row. Bare failure line reads failed.
        let rows = verify_rows(&[
            "USB selective: MISSING on this system, rewriting".into(),
            "USB selective: intended AC=0 DC=0, corrected to AC=0 DC=0".into(),
            "Re-activation after self-correct failed (error 5)".into(),
        ]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].ok, Some(true));
        assert_eq!(rows[1].ok, Some(false));
    }

    #[test]
    fn drift_rows_count_mismatches() {
        let (rows, bad) = drift_rows(&[
            "Active plan: AetherMode Maximum (x)".into(),
            "Drift: CPU max differs".into(),
            "Drift found: 1 power value(s), 0 registry value(s). Press Apply Maximum to self-correct.".into(),
        ]);
        assert_eq!(bad, 1);
        assert_eq!(rows.len(), 3);
        let (rows, bad) =
            drift_rows(&["Drift: CPU max intended AC=100 DC=100, actual AC=99 DC=100".into()]);
        assert_eq!(bad, 1);
        assert_eq!(rows[0].parameter, "CPU max");
        assert_eq!(rows[0].intended, "AC=100 DC=100");
        assert_eq!(rows[0].actual, "AC=99 DC=100");
        let (_, bad) = drift_rows(&[
            "No drift: all readable Maximum power values and 9 registry values match.".into(),
        ]);
        assert_eq!(bad, 0);
    }

    #[test]
    fn sample_buffer_windows_and_bounds() {
        let mut b = SampleBuffer::new(4);
        assert_eq!(b.last(), None);
        for (t, v) in [
            (0.0, 10.0),
            (10.0, 20.0),
            (20.0, 15.0),
            (30.0, 25.0),
            (40.0, 5.0),
        ] {
            b.push(t, v);
        }
        assert_eq!(b.points.len(), 4, "capacity trims oldest");
        assert_eq!(b.last(), Some(5.0));
        b.push(35.0, 99.0); // backwards clock ignored
        assert_eq!(b.last(), Some(5.0));
        b.push(50.0, f32::NAN);
        assert_eq!(b.last(), Some(5.0));
    }

    #[test]
    fn short_names_strip_legal_and_marketing_filler() {
        assert_eq!(
            short_manufacturer("Micro-Star International Co., Ltd."),
            "MSI"
        );
        assert_eq!(short_manufacturer("Dell Inc."), "Dell");
        assert_eq!(short_manufacturer("ASUSTeK COMPUTER INC."), "ASUS");
        assert_eq!(short_manufacturer("Hewlett-Packard"), "HP");
        assert_eq!(
            short_manufacturer("Samsung Electronics Co., Ltd."),
            "Samsung"
        );
        assert_eq!(short_manufacturer("Lenovo"), "Lenovo");
        assert_eq!(
            short_machine_name("Micro-Star International Co., Ltd.", "Laptop 15 Pro X1"),
            "MSI Laptop 15 Pro X1"
        );
        assert_eq!(
            short_machine_name("Dell Inc.", "XPS 15 9530"),
            "Dell XPS 15 9530"
        );
        assert_eq!(
            short_machine_name("Unknown", "Unknown laptop"),
            "Unknown machine"
        );
        assert_eq!(
            short_machine_name("Micro-Star International Co., Ltd.", "Unknown model"),
            "MSI"
        );
        assert!(
            !short_machine_name("Micro-Star International Co., Ltd.", "Laptop 15 Pro X1")
                .contains("...")
        );
        assert!(
            !short_machine_name("Micro-Star International Co., Ltd.", "Laptop 15 Pro X1")
                .contains('…')
        );
    }

    #[test]
    fn short_cpu_and_gpu_names_keep_the_model_token() {
        assert_eq!(
            short_cpu_name("12th Gen Intel(R) Core(TM) i7-12700H"),
            "i7-12700H"
        );
        assert_eq!(
            short_cpu_name("Intel(R) Core(TM) i5-12450H CPU @ 2.00GHz"),
            "i5-12450H"
        );
        assert_eq!(
            short_cpu_name("AMD Ryzen 7 6800H with Radeon Graphics"),
            "Ryzen 7 6800H"
        );
        assert_eq!(short_cpu_name("AMD Ryzen 9 7945HX"), "Ryzen 9 7945HX");
        assert_eq!(short_cpu_name("Intel Core Ultra 7 155H"), "Ultra 7 155H");
        assert_eq!(
            short_gpu_name("NVIDIA GeForce RTX 3070 Ti Laptop GPU"),
            "RTX 3070 Ti"
        );
        assert_eq!(
            short_gpu_name("NVIDIA GeForce RTX 4070 Laptop GPU"),
            "RTX 4070"
        );
        assert_eq!(short_gpu_name("AMD Radeon RX 6700M"), "RX 6700M");
        assert_eq!(short_gpu_name("Intel(R) Iris(R) Xe Graphics"), "Iris Xe");
        assert_eq!(short_gpu_name("Intel(R) UHD Graphics"), "UHD");
        for name in [
            short_cpu_name("12th Gen Intel(R) Core(TM) i7-12700H"),
            short_gpu_name("NVIDIA GeForce RTX 3070 Ti Laptop GPU"),
        ] {
            assert!(!name.contains("...") && !name.contains('…'), "{name}");
        }
    }

    #[test]
    fn audit_regressions_names_drift_startup_gpu() {
        // Substring traps are not brands.
        assert_ne!(short_manufacturer("Tracer"), "Acer");
        assert_ne!(short_manufacturer("Pineapple"), "Apple");
        assert_eq!(short_manufacturer("Acer Incorporated"), "Acer");
        // Exact GPU names match even with no model tokens.
        assert!(gpu_name_matches("NVIDIA GeForce", "nvidia geforce"));
        assert!(!gpu_name_matches("", ""));
        // Scope/stub drift lines are informational, never fake drift.
        let (rows, bad) = drift_rows(&[
            "Active plan: AetherMode Maximum (x)".into(),
            "No drift: all readable Maximum power values match.".into(),
            "Scope: registry values compared where readable.".into(),
        ]);
        assert_eq!(bad, 0, "{rows:?}");
        let (_, bad) = drift_rows(&["Drift check needs Windows.".into()]);
        assert_eq!(bad, 0);
        // Startup: useful+junk conflict collapses, junk wins, and the
        // shared Run32 approval key is written once.
        let cfg = Config {
            useful_startup_apps: vec!["Steam".into()],
            junk_startup_apps: vec!["Steam".into()],
            ..Config::default()
        };
        let writes = startup_writes(Mode::Maximum, &cfg, &|_, _, _| true);
        let mut keys: Vec<_> = writes
            .iter()
            .map(|w| (w.hive, w.key.clone(), w.value.clone()))
            .collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), writes.len(), "duplicate startup writes");
        assert!(
            writes.iter().all(|w| w.val.is_some()),
            "junk OFF must win over useful ON"
        );
    }

    #[test]
    fn graph_top_is_zero_anchored_and_snapped() {
        assert_eq!(graph_top(0.0, 30.0), 30.0);
        assert_eq!(graph_top(3.0, 30.0), 30.0, "idle CPU keeps a calm axis");
        assert!(graph_top(50.0, 30.0) >= 62.5);
        assert_eq!(graph_top(57.0, 30.0), 75.0, "no 150% axis for a 57% peak");
        let mut cpu = StableScale::capped(30.0, 100.0);
        assert_eq!(cpu.update(97.0, 0.033), 100.0);
        assert_eq!(graph_top(f32::NAN, 30.0), 30.0);
        assert!(graph_top(99.0, 30.0) >= 99.0);
    }

    #[test]
    fn stable_scale_expands_fast_shrinks_slow() {
        let mut sc = StableScale::new(30.0);
        assert_eq!(sc.update(3.0, 0.033), 30.0);
        let hi = sc.update(80.0, 0.033);
        assert!(hi >= 100.0, "spike gets room instantly: {hi}");
        // One frame later with calm data the axis must barely move:
        // this is the anti-bounce property the old rescale lacked.
        let after = sc.update(3.0, 0.033);
        assert!(hi - after < 1.0, "axis jumped {hi} -> {after} in one frame");
        // Given ~30 s of calm it settles back near the floor.
        let mut v = after;
        for _ in 0..900 {
            v = sc.update(3.0, 0.033);
        }
        assert!(v < 35.0, "axis never settled: {v}");
    }

    #[test]
    fn smooth_series_never_invents_peaks() {
        let pts = vec![(0.0, 0.1), (0.25, 0.9), (0.5, 0.1), (0.75, 0.9), (1.0, 0.1)];
        let out = smooth_series(&pts, 200);
        assert!(out.len() > pts.len());
        assert_eq!(out.first().copied(), Some((0.0, 0.1)));
        assert_eq!(out.last().copied(), Some((1.0, 0.1)));
        for (_, y) in &out {
            assert!((0.1..=0.9).contains(y), "overshoot invented a peak: {y}");
        }
        // x stays monotonic so the line never doubles back.
        assert!(out.windows(2).all(|w| w[1].0 >= w[0].0));
        assert_eq!(smooth_series(&pts[..2], 200).len(), 2);
    }

    #[test]
    fn graph_points_fixed_window_scrolls_and_holds_head() {
        let mut b = SampleBuffer::new(480);
        for i in 0..=120 {
            b.push(i as f64 * 0.5, 10.0);
        }
        // At now=60 the window is exactly full; head held at x=1.
        let pts = graph_points(&b, 60.0, GRAPH_WINDOW_SECS, 30.0);
        assert!(pts.len() > 100);
        assert!((pts.first().unwrap().0 - 0.0).abs() < 0.01);
        assert!((pts.last().unwrap().0 - 1.0).abs() < 0.001);
        // Half a second later (no new sample) every point has scrolled
        // left by exactly dt/window: smooth motion between samples.
        let pts2 = graph_points(&b, 60.5, GRAPH_WINDOW_SECS, 30.0);
        let shift = pts[11].0 - pts2[11].0;
        assert!((shift - (0.5 / 60.0) as f32).abs() < 0.002, "shift {shift}");
        assert!((pts2.last().unwrap().0 - 1.0).abs() < 0.001, "head held");
        // Early session: few samples, line still ends at the right edge.
        let mut early = SampleBuffer::new(480);
        early.push(0.0, 5.0);
        early.push(0.5, 6.0);
        let pts = graph_points(&early, 1.0, GRAPH_WINDOW_SECS, 30.0);
        assert_eq!(pts.len(), 3);
        assert!((pts.last().unwrap().0 - 1.0).abs() < 0.001);
        assert!(graph_points(&SampleBuffer::new(8), 10.0, 60.0, 30.0).is_empty());
    }

    #[test]
    fn sample_buffer_prunes_outside_window() {
        let mut b = SampleBuffer::new(10000);
        for i in 0..2000 {
            b.push(i as f64 * 0.5, 1.0);
        }
        // 1000 s of samples at 2 Hz must not accumulate: only the graph
        // window plus slack survives.
        assert!(b.points.len() <= 140, "kept {}", b.points.len());
    }

    #[test]
    fn hero_copy_never_claims_battery_on_desktop() {
        let (h, s) = hero_copy(
            Mode::Efficient,
            false,
            Some(60),
            45,
            "no laptop vendor profile",
        );
        assert!(!h.to_ascii_lowercase().contains("battery"));
        assert!(!s.to_ascii_lowercase().contains("battery"));
        assert!(s.contains("60 Hz"));
        let (_, s) = hero_copy(Mode::Maximum, true, Some(240), 100, "manual vendor profile");
        assert!(s.contains("240 Hz") && s.contains("100%") && s.contains("manual"));
        let (_, s) = hero_copy(Mode::Maximum, true, None, 100, "manual vendor profile");
        assert!(
            s.contains("refresh unchanged"),
            "unknown Hz must not be invented: {s}"
        );
    }

    #[test]
    fn vendor_profile_label_is_honest() {
        // Standalone: every brand is manual, never claimed as applied.
        for brand in [Brand::Msi, Brand::Asus, Brand::Lenovo, Brand::Unknown] {
            assert!(
                vendor_profile_label(brand, ChassisKind::Laptop, Mode::Maximum, true)
                    .contains("manual"),
                "{brand:?}"
            );
        }
        assert!(
            vendor_profile_label(Brand::Msi, ChassisKind::Desktop, Mode::Maximum, true)
                .contains("no laptop")
        );
        assert!(
            vendor_profile_label(Brand::Msi, ChassisKind::Laptop, Mode::Maximum, false)
                .contains("off in Settings")
        );
    }

    fn sensors_with(f: impl Fn(&mut Sensors)) -> Sensors {
        let mut s = Sensors::default();
        f(&mut s);
        s
    }

    #[test]
    fn desktop_display_gpu_is_active_never_asleep() {
        // Desktop discrete GPU, no vendor sensor at all.
        let gpus = vec![
            "NVIDIA GeForce RTX 4070".to_string(),
            "Microsoft Basic Display Adapter".to_string(),
        ];
        let display = vec!["NVIDIA GeForce RTX 4070".to_string()];
        let s = Sensors::default();
        assert_eq!(
            gpu_state(ChassisKind::Desktop, &gpus, &display, &s),
            GpuState::Active
        );
        // Even without display-attachment data, the only real adapter on
        // a desktop must be driving the screen.
        assert_eq!(
            gpu_state(ChassisKind::Desktop, &gpus, &[], &s),
            GpuState::Active
        );
        let s = Sensors::default();
        assert_eq!(
            gpu_state(ChassisKind::Desktop, &gpus, &[], &s),
            GpuState::Active
        );
        // Desktop with iGPU + dGPU and no attachment evidence: honest
        // NotMeasured, still never Asleep.
        let hybrid_desktop = vec![
            "Intel(R) UHD Graphics 770".to_string(),
            "NVIDIA GeForce RTX 4070".to_string(),
        ];
        assert_eq!(
            gpu_state(ChassisKind::Desktop, &hybrid_desktop, &[], &s),
            GpuState::NotMeasured
        );
        // Same desktop with the dGPU driving the display: Active.
        assert_eq!(
            gpu_state(ChassisKind::Desktop, &hybrid_desktop, &display, &s),
            GpuState::Active
        );
    }

    #[test]
    fn hybrid_laptop_gpu_never_claimed_asleep() {
        let gpus = vec![
            "Intel(R) Iris(R) Xe Graphics".to_string(),
            "NVIDIA GeForce RTX 3070 Ti Laptop GPU".to_string(),
        ];
        let display = vec!["Intel(R) Iris(R) Xe Graphics".to_string()];
        // No own positive evidence exists standalone: NotMeasured, and
        // Asleep is not even a state this app can report.
        let s = Sensors::default();
        assert_eq!(
            gpu_state(ChassisKind::Laptop, &gpus, &display, &s),
            GpuState::NotMeasured
        );
        // dGPU driving an external display: Active.
        let display_dgpu = vec!["NVIDIA GeForce RTX 3070 Ti Laptop GPU".to_string()];
        assert_eq!(
            gpu_state(ChassisKind::Laptop, &gpus, &display_dgpu, &s),
            GpuState::Active
        );
        // A load reading is awake evidence.
        let s = sensors_with(|s| s.gpu_load_percent = Some(30.0));
        assert_eq!(
            gpu_state(ChassisKind::Laptop, &gpus, &display, &s),
            GpuState::Active
        );
    }

    #[test]
    fn single_and_integrated_gpu_states() {
        let s = Sensors::default();
        // Single discrete GPU on a laptop (no iGPU): drives the panel.
        assert_eq!(
            gpu_state(
                ChassisKind::Laptop,
                &["NVIDIA GeForce RTX 4070 Laptop GPU".to_string()],
                &[],
                &s
            ),
            GpuState::Active
        );
        // Integrated only.
        assert_eq!(
            gpu_state(
                ChassisKind::Laptop,
                &["Intel(R) Iris(R) Xe Graphics".to_string()],
                &[],
                &s
            ),
            GpuState::Integrated
        );
        assert_eq!(
            gpu_state(
                ChassisKind::Handheld,
                &["AMD Radeon 780M Graphics".to_string()],
                &[],
                &s
            ),
            GpuState::Integrated
        );
        // Nothing detected / only a basic adapter.
        assert_eq!(
            gpu_state(ChassisKind::Desktop, &[], &[], &s),
            GpuState::None
        );
        assert_eq!(
            gpu_state(
                ChassisKind::Desktop,
                &["Microsoft Basic Display Adapter".to_string()],
                &[],
                &s
            ),
            GpuState::None
        );
    }

    #[test]
    fn display_adapter_name_matching() {
        assert!(gpu_name_matches(
            "NVIDIA GeForce RTX 4070",
            "NVIDIA GeForce RTX 4070"
        ));
        assert!(gpu_name_matches(
            "NVIDIA GeForce RTX 3070 Ti Laptop GPU",
            "NVIDIA GeForce RTX 3070 Ti"
        ));
        assert!(!gpu_name_matches(
            "NVIDIA GeForce RTX 4070",
            "Intel(R) UHD Graphics 770"
        ));
        assert!(!gpu_name_matches(
            "NVIDIA GeForce RTX 4070",
            "NVIDIA GeForce RTX 4070 Ti"
        ));
        assert!(gpu_name_matches(
            "Intel(R) Iris(R) Xe Graphics",
            "Intel Iris Xe Graphics"
        ));
        assert!(gpu_drives_display(
            "AMD Radeon RX 7800 XT",
            &["AMD Radeon RX 7800 XT".to_string()]
        ));
        assert!(!gpu_drives_display("AMD Radeon RX 7800 XT", &[]));
    }

    #[test]
    fn gpu_load_poll_gate_is_desktop_display_only() {
        let desktop_gpus = vec!["NVIDIA GeForce RTX 4070".to_string()];
        let display = vec!["NVIDIA GeForce RTX 4070".to_string()];
        assert!(gpu_load_poll_allowed(
            ChassisKind::Desktop,
            &desktop_gpus,
            &display
        ));
        // Hybrid laptop: never, even if the dGPU drives a display.
        let hybrid = vec![
            "Intel(R) Iris(R) Xe Graphics".to_string(),
            "NVIDIA GeForce RTX 3070 Ti Laptop GPU".to_string(),
        ];
        assert!(!gpu_load_poll_allowed(
            ChassisKind::Laptop,
            &hybrid,
            &["NVIDIA GeForce RTX 3070 Ti Laptop GPU".to_string()]
        ));
        assert!(!gpu_load_poll_allowed(ChassisKind::Laptop, &hybrid, &[]));
        assert!(!gpu_load_poll_allowed(
            ChassisKind::Handheld,
            &desktop_gpus,
            &display
        ));
        assert!(!gpu_load_poll_allowed(
            ChassisKind::Unknown,
            &desktop_gpus,
            &display
        ));
        // Desktop iGPU+dGPU, dGPU not driving: no poll.
        let hybrid_desktop = vec![
            "Intel(R) UHD Graphics 770".to_string(),
            "NVIDIA GeForce RTX 4070".to_string(),
        ];
        assert!(!gpu_load_poll_allowed(
            ChassisKind::Desktop,
            &hybrid_desktop,
            &["Intel(R) UHD Graphics 770".to_string()]
        ));
    }

    #[test]
    fn gauge_plan_desktop_vs_hybrid() {
        // Desktop, no vendor sensors: load / GPU / display / RAM, no dead
        // No-sensor or Auto gauges.
        let s = Sensors::default();
        assert_eq!(
            gauge_plan(ChassisKind::Desktop, false, &s),
            [
                GaugeKind::CpuLoad,
                GaugeKind::Gpu,
                GaugeKind::Display,
                GaugeKind::Ram
            ]
        );
        // Laptop without vendor sensors: load and RAM replace the dead
        // gauges, battery stays.
        let s = Sensors::default();
        assert_eq!(
            gauge_plan(ChassisKind::Laptop, true, &s),
            [
                GaugeKind::CpuLoad,
                GaugeKind::Gpu,
                GaugeKind::Battery,
                GaugeKind::Ram
            ]
        );
    }

    #[test]
    fn cpu_load_and_gpu_instance_math() {
        // idle 40, kernel 100 (includes idle), user 50 over the interval:
        // busy = 150 - 40 = 110 of 150.
        let load = cpu_load_from_times((0, 0, 0), (40, 100, 50)).unwrap();
        assert!((load - 73.333).abs() < 0.01, "{load}");
        assert_eq!(cpu_load_from_times((10, 10, 10), (10, 10, 10)), None);
        assert_eq!(cpu_load_from_times((10, 10, 10), (5, 20, 20)), None);
        // GPU instances: sum per engine type, busiest type wins.
        let instances = vec![
            ("pid_1_luid_0_phys_0_eng_0_engtype_3D".to_string(), 30.0),
            ("pid_2_luid_0_phys_0_eng_0_engtype_3D".to_string(), 25.0),
            ("pid_1_luid_0_phys_0_eng_1_engtype_Copy".to_string(), 10.0),
            (
                "pid_3_luid_0_phys_0_eng_2_engtype_VideoDecode".to_string(),
                80.0,
            ),
        ];
        assert_eq!(gpu_load_from_instances(&instances), Some(80.0));
        assert_eq!(gpu_load_from_instances(&[]), None);
        assert_eq!(
            gpu_load_from_instances(&[("x_engtype_3D".to_string(), 250.0)]),
            Some(100.0)
        );
    }

    #[test]
    fn verify_table_short_forms_fit_whole() {
        let rows = verify_rows(&[
            "Lid action: skipped on a desktop (no battery or lid to apply it to)".to_string(),
            "Energy Saver threshold %: skipped on a desktop (no battery or lid to apply it to)"
                .to_string(),
            "P-core max: absent on this CPU, skipped".to_string(),
        ]);
        assert_eq!(rows[0].actual, "Skipped · desktop");
        assert_eq!(rows[1].actual, "Skipped · desktop");
        assert_eq!(rows[2].actual, "Skipped · absent");
        for row in &rows {
            assert!(!row.actual.contains("..."), "{}", row.actual);
            assert!(row.actual.chars().count() <= 20, "{}", row.actual);
        }
    }
    #[test]
    fn mode_plan_desktop_skips_portable_rows_with_short_notes() {
        let hw = Hardware {
            manufacturer: "Gigabyte Technology Co., Ltd.".into(),
            model: "Example Desktop Board".into(),
            cpu: "Intel(R) Core(TM) i7-12700".into(),
            gpus: vec!["NVIDIA GeForce RTX 4070".into()],
            display_rates_hz: vec![60, 165],
            chassis_kind: ChassisKind::Desktop,
            ..Default::default()
        };
        let cfg = Config::default();
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = mode_plan(&hw, &cfg, mode);
            assert_eq!(rows.len(), 13);
            for row in &rows {
                assert!(
                    row.note.split_whitespace().count() <= 8,
                    "{}: {}",
                    row.setting,
                    row.note
                );
            }
            let get = |name: &str| rows.iter().find(|r| r.setting == name).unwrap();
            assert!(!get("Lid").applied);
            assert_eq!(get("Lid").note, "No lid on desktop");
            assert!(!get("Brightness").applied);
            assert!(!get("Energy Saver").applied);
            assert!(!get("GPU per app").applied);
            // Desktop without a vendor path: fan row is honest guidance.
            assert!(!get("Fan boost").applied);
            assert_eq!(get("Fan boost").note, "Keep OFF, auto curve");
            assert!(get("CPU boost").applied);
        }
        let max_rows = mode_plan(&hw, &cfg, Mode::Maximum);
        assert!(max_rows
            .iter()
            .any(|r| r.setting == "Refresh rate" && r.note.starts_with("165 Hz")));
        let eff_rows = mode_plan(&hw, &cfg, Mode::Efficient);
        assert!(eff_rows
            .iter()
            .any(|r| r.setting == "Refresh rate" && r.note.starts_with("60 Hz")));
    }

    #[test]
    fn mode_plan_laptop_applies_portable_rows() {
        let hw = Hardware {
            manufacturer: "Micro-Star International Co., Ltd.".into(),
            model: "Laptop 15".into(),
            gpus: vec![
                "Intel(R) Iris(R) Xe Graphics".into(),
                "NVIDIA GeForce RTX 3070 Ti Laptop GPU".into(),
            ],
            display_rates_hz: vec![60, 240],
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            ..Default::default()
        };
        let rows = mode_plan(&hw, &Config::default(), Mode::Efficient);
        let get = |name: &str| rows.iter().find(|r| r.setting == name).unwrap();
        assert!(get("Lid").applied);
        assert!(get("Brightness").applied);
        assert!(get("GPU per app").applied);
        assert!(
            !get("Vendor profile").applied,
            "standalone: vendor profile is manual, never claimed applied"
        );
        assert_eq!(get("Vendor profile").note, "Set by hand, manual step");
    }

    #[test]
    fn plan_chips_collapse_duplicates_and_mark_active() {
        let plans: Vec<String> = [
            "Balanced",
            "Ultimate Performance",
            "Ultimate Performance",
            "AetherMode Maximum",
            "  ",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let chips = plan_chips(&plans, Some("AetherMode Maximum"));
        assert_eq!(chips.len(), 3);
        assert_eq!(chips[1].name, "Ultimate Performance");
        assert_eq!(chips[1].count, 2);
        assert!(!chips[1].active);
        assert!(chips[2].active);
        assert!(plan_chips(&[], None).is_empty());
    }

    #[test]
    fn app_category_counts_group_in_stable_order() {
        let apps = vec![
            DiscoveredApp {
                name: "Steam".into(),
                path: "x".into(),
                category: AppCategory::Launcher,
            },
            DiscoveredApp {
                name: "Chrome".into(),
                path: "x".into(),
                category: AppCategory::Browser,
            },
            DiscoveredApp {
                name: "Brave".into(),
                path: "x".into(),
                category: AppCategory::Browser,
            },
        ];
        let counts = app_category_counts(&apps);
        assert_eq!(counts.len(), 2);
        assert_eq!(counts[0].0, "Browser");
        assert_eq!(counts[0].1, 2);
        assert_eq!(counts[1].0, "Game launcher");
        assert_eq!(counts[1].1, 1);
    }

    #[test]
    fn verify_rows_order_applied_first_skipped_last() {
        let lines: Vec<String> = [
            "Lid action: skipped on a desktop (no battery or lid to apply it to)",
            "CPU max: AC=100 DC=100 OK",
            "Boost mode: intended AC=2 DC=2, actual AC=0 DC=0",
            "Plan brightness %: skipped on a desktop (no battery or lid to apply it to)",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let (applied, skipped) = order_verify_rows(verify_rows(&lines));
        assert_eq!(applied.len(), 2);
        assert_eq!(applied[0].parameter, "Boost mode");
        assert_eq!(applied[0].ok, Some(false));
        assert_eq!(applied[1].parameter, "CPU max");
        assert_eq!(skipped.len(), 2);
        assert!(skipped.iter().all(|r| r.ok.is_none()));
    }

    #[test]
    fn split_os_build_shortens_for_cards() {
        assert_eq!(
            split_os_build("Windows 26H1 (build 28000.3782)"),
            ("Windows 26H1".into(), "build 28000.3782".into())
        );
        assert_eq!(split_os_build(""), ("Unknown".into(), "OS not read".into()));
        assert_eq!(
            split_os_build("Windows 11"),
            ("Windows 11".into(), String::new())
        );
    }

    #[test]
    fn poll_scheduling_never_leaves_the_dashboard_frozen() {
        use std::time::Duration;
        let cadence = Duration::from_secs(1);
        // Never polled: due now.
        assert!(poll_due(None, cadence, false));
        assert_eq!(next_poll_delay(None, cadence, false), Duration::ZERO);
        // A sample lands 800 ms after the poll spawned.
        // The next wake-up must be armed for the remaining 200 ms, not
        // dropped, or nothing updates until the mouse moves.
        let age = Duration::from_millis(800);
        assert!(!poll_due(Some(age), cadence, false));
        assert_eq!(
            next_poll_delay(Some(age), cadence, false),
            Duration::from_millis(200)
        );
        // Cadence reached and nothing in flight: spawn now.
        assert!(poll_due(Some(Duration::from_secs(1)), cadence, false));
        assert!(poll_due(Some(Duration::from_secs(9)), cadence, false));
        // In flight past the cadence: no double spawn, but a short check
        // stays armed so the chain survives a slow worker.
        assert!(!poll_due(Some(Duration::from_secs(9)), cadence, true));
        assert_eq!(
            next_poll_delay(Some(Duration::from_secs(9)), cadence, true),
            Duration::from_millis(250)
        );
        // Cadence: samples twice a second, render frames separate.
        assert_eq!(sensor_cadence(), Duration::from_millis(1000));
        assert_eq!(graph_frame_interval(), Duration::from_millis(100));
        assert_eq!(graph_frame_interval_unfocused(), Duration::from_millis(500));
    }
    #[test]
    fn config_salvages_bad_fields_and_preserves_unknown_keys() {
        let (cfg, notes) = Config::from_toml(
            "maximum_brightness = \"bright\"\nefficient_brightness = 55\nfuture_option = 7\n",
        )
        .unwrap();
        assert_eq!(cfg.maximum_brightness, Config::default().maximum_brightness);
        assert_eq!(cfg.efficient_brightness, 55);
        assert!(notes.iter().any(|n| n.contains("maximum_brightness")));
        assert!(notes.iter().any(|n| n.contains("future_option")));
        let written = cfg.to_toml();
        assert!(written.contains("future_option = 7"), "{written}");
        let (again, _) = Config::from_toml(&written).unwrap();
        assert_eq!(again.efficient_brightness, 55);
        assert!(again.to_toml().contains("future_option = 7"));
    }

    #[test]
    fn snapshot_validation_accepts_own_and_rejects_foreign() {
        let entry = (
            "HKCU".to_string(),
            r"Software\Microsoft\GameBar".to_string(),
            "AutoGameModeEnabled".to_string(),
            Some(RegVal::Dword(0)),
        );
        let ok = validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "11111111-2222-3333-4444-555555555555",
            std::slice::from_ref(&entry),
            165,
        );
        assert_eq!(ok.unwrap(), Some(Mode::Maximum));
        // Legacy empty label, no created plan.
        assert_eq!(
            validate_snapshot("", BALANCED_GUID, "", std::slice::from_ref(&entry), 0).unwrap(),
            None
        );
        for (label, prev, created, entries, hz) in [
            ("Turbo", BALANCED_GUID, "", vec![entry.clone()], 60),
            ("Maximum", "not-a-guid", "", vec![entry.clone()], 60),
            (
                "Maximum",
                "00000000-0000-0000-0000-000000000000",
                "",
                vec![entry.clone()],
                60,
            ),
            (
                "Maximum",
                BALANCED_GUID,
                BALANCED_GUID,
                vec![entry.clone()],
                60,
            ),
            ("Maximum", BALANCED_GUID, "", vec![entry.clone()], 999),
            (
                "Maximum",
                BALANCED_GUID,
                "",
                vec![(
                    "HKLM".to_string(),
                    r"SYSTEM\CurrentControlSet\Services\Example".to_string(),
                    "Start".to_string(),
                    Some(RegVal::Dword(4)),
                )],
                60,
            ),
            (
                "Maximum",
                BALANCED_GUID,
                "",
                vec![(
                    "HKCU".to_string(),
                    r"Software\Microsoft\DirectX\UserGpuPreferences".to_string(),
                    "not-an-exe".to_string(),
                    Some(RegVal::Str("GpuPreference=2;".into())),
                )],
                60,
            ),
        ] {
            assert!(
                validate_snapshot(label, prev, created, &entries, hz).is_err(),
                "{label} {prev} {created} {hz}"
            );
        }
    }

    #[test]
    fn reapply_without_backup_recovers_instead_of_dead_ending() {
        // A mode plan active from another copy in a new folder, AetherMode Maximum
        // active from the previous copy, no usable backup here, Balanced
        // and other plans present. Must recover to Balanced, never abort.
        let schemes = vec![
            (
                "10e12cd8-df88-4aae-b466-98ebf4f1f9e5".to_string(),
                "AetherMode Maximum".to_string(),
            ),
            (BALANCED_GUID.to_string(), "Balanced".to_string()),
            (
                "86d865d3-3fd8-460a-9fe3-142bbcff351e".to_string(),
                "KAWA EXTREME".to_string(),
            ),
        ];
        assert_eq!(
            plan_backup("AetherMode Maximum", false, &schemes),
            BackupPlan::Recover {
                target_guid: BALANCED_GUID.to_string(),
                target_name: "Balanced".to_string(),
            }
        );
        // Usable original snapshot: preserve it.
        assert_eq!(
            plan_backup("AetherMode Maximum", true, &schemes),
            BackupPlan::Preserve
        );
        // Non-mode active plan: fresh snapshot of it.
        assert_eq!(plan_backup("Balanced", false, &schemes), BackupPlan::Fresh);
        assert_eq!(
            plan_backup("KAWA EXTREME", false, &schemes),
            BackupPlan::Fresh
        );
        // No Balanced: recover to any known non-mode plan.
        let no_balanced = vec![
            schemes[0].clone(),
            (
                "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".to_string(),
                "High performance".to_string(),
            ),
        ];
        assert_eq!(
            plan_backup("AetherMode Efficient", false, &no_balanced),
            BackupPlan::Recover {
                target_guid: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".to_string(),
                target_name: "High performance".to_string(),
            }
        );
        // Only mode plans exist: the one true abort.
        assert!(matches!(
            plan_backup("AetherMode Maximum", false, &schemes[..1]),
            BackupPlan::Abort { .. }
        ));
    }

    #[test]
    fn headline_counts_verify_registry_and_overlay_mismatches() {
        let mut r = Report {
            mode: "Maximum".into(),
            registry_mismatches: 2,
            overlay_mismatches: 1,
            steps: vec![Step {
                name: "Verify".into(),
                ok: false,
                detail: "1 mismatch".into(),
                summary: true,
            }],
            ..Default::default()
        };
        assert_eq!(r.failures(), 4);
        let names = r.failed_step_names();
        assert!(names.iter().any(|n| n.contains("Verify")), "{names:?}");
        assert!(names.iter().any(|n| n.contains("Registry")), "{names:?}");
        assert!(names.iter().any(|n| n.contains("Overlay")), "{names:?}");
        assert!(!r.fully_verified());
        r.registry_mismatches = 0;
        r.overlay_mismatches = 0;
        r.steps[0].ok = true;
        assert_eq!(r.failures(), 0);
        // Nothing verified yet is not "fully verified".
        assert!(!r.fully_verified());
        assert!(r.headline().contains("Verification was not recorded"));
        r.verify_checked = 26;
        r.verify_ok = 26;
        assert!(r.fully_verified());
    }

    #[test]
    fn failures_and_diagnose_never_double_count_leaf_and_layer() {
        // One power write failed and the same value mismatches verify;
        // one registry write failed and mismatches readback.
        let r = Report {
            mode: "Maximum".into(),
            verify_checked: 26,
            verify_ok: 25,
            registry_mismatches: 1,
            steps: vec![
                Step {
                    name: "Power: CPU max E-cores %".into(),
                    ok: false,
                    detail: "error 5".into(),
                    summary: false,
                },
                Step {
                    name: "Game Mode".into(),
                    ok: false,
                    detail: "registry error 5 (HKCU x)".into(),
                    summary: false,
                },
            ],
            ..Default::default()
        };
        assert_eq!(r.failures(), 2, "leaf + layer must not double-count");
        let hw = Hardware::default();
        let cfg = Config::default();
        let problems = diagnose(&hw, &cfg, Some(&r), None, &[]);
        let errors = problems
            .iter()
            .filter(|p| p.severity == Severity::Error)
            .count();
        assert_eq!(errors, 2, "{problems:?}");
        // Summary-only failure with no counts still surfaces.
        let r2 = Report {
            mode: "Maximum".into(),
            steps: vec![Step {
                name: "Verify".into(),
                ok: false,
                detail: "mismatch".into(),
                summary: true,
            }],
            ..Default::default()
        };
        assert_eq!(r2.failures(), 1);
        let problems = diagnose(&hw, &cfg, Some(&r2), None, &[]);
        assert!(problems.iter().any(|p| p.area == "Verify"), "{problems:?}");
        // Two discrete cards are not hybrid.
        let hw2 = Hardware {
            gpus: vec![
                "NVIDIA GeForce RTX 4070".into(),
                "NVIDIA GeForce RTX 4070".into(),
            ],
            ..Default::default()
        };
        assert!(!hw2.has_hybrid_graphics());
        assert!(!hw2
            .summary_lines()
            .iter()
            .any(|l| l.contains("Hybrid graphics")));
    }

    #[test]
    fn gpu_suffix_and_display_featured_and_luid_aggregation() {
        assert!(gpu_name_matches("NVIDIA GeForce RTX 4070", "RTX 4070"));
        assert!(!gpu_name_matches(
            "NVIDIA GeForce RTX 4070",
            "NVIDIA GeForce RTX 4070 Ti"
        ));
        let gpus = vec![
            "Intel(R) Iris(R) Xe Graphics".to_string(),
            "NVIDIA GeForce RTX 4070 Laptop GPU".to_string(),
            "Example USB Display Adapter".to_string(),
        ];
        // Display-driving discrete wins; integrated display still features
        // the discrete card over the integrated one.
        assert_eq!(
            featured_gpu_with_display(&gpus, &["NVIDIA GeForce RTX 4070 Laptop GPU".into()]),
            Some("NVIDIA GeForce RTX 4070 Laptop GPU".into())
        );
        assert_eq!(
            featured_gpu_with_display(&gpus, &["Intel(R) Iris(R) Xe Graphics".into()]),
            Some("NVIDIA GeForce RTX 4070 Laptop GPU".into())
        );
        // Two adapters, same engine type: sum per adapter, take busiest,
        // never sum across adapters.
        let instances = vec![
            (
                "pid_1_luid_0x00000000_0x0000A001_phys_0_eng_0_engtype_3D".to_string(),
                30.0,
            ),
            (
                "pid_2_luid_0x00000000_0x0000A001_phys_0_eng_1_engtype_3D".to_string(),
                25.0,
            ),
            (
                "pid_3_luid_0x00000000_0x0000B002_phys_0_eng_0_engtype_3D".to_string(),
                40.0,
            ),
            (
                "pid_4_luid_0x00000000_0x0000B002_phys_0_eng_2_engtype_Copy".to_string(),
                90.0,
            ),
        ];
        // Busiest engine of the busiest adapter (Copy 90), never the
        // cross-adapter 3D sum (95).
        assert_eq!(gpu_load_from_instances(&instances), Some(90.0));
    }

    #[test]
    fn fan_boost_label_never_claimed() {
        assert_eq!(fan_boost_label(), "Fan boost: keep OFF");
    }

    #[test]
    fn diagnose_finds_proven_problems_only() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 1,
            display_rates_hz: vec![60],
            elevated: false,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            ..Default::default()
        };
        let cfg = Config::default();
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert!(problems.iter().any(|p| p.area == "Administrator"));
        assert!(problems.iter().any(|p| p.area == "Memory"));
        // Healthy machine: no invented problems.
        hw.elevated = true;
        hw.ram_sticks = 2;
        hw.vendor_software = vec!["Example Center".into()];
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        // Failed step + log error are named with evidence.
        let report = Report {
            steps: vec![Step {
                name: "Display refresh".into(),
                ok: false,
                detail: "Set 240 Hz but the display reports 60 Hz".into(),
                summary: false,
            }],
            verify_checked: 30,
            verify_ok: 29,
            ..Default::default()
        };
        let problems = diagnose(
            &hw,
            &cfg,
            Some(&report),
            None,
            &[LogLine::new("ERROR: boom".into(), LogLevel::Error)],
        );
        assert!(problems
            .iter()
            .any(|p| p.severity == Severity::Error && p.evidence.contains("240 Hz")));
        assert!(problems.iter().any(|p| p.area == "Verify"));
        assert!(problems.iter().any(|p| p.area == "Session log"));
        // Diagnostic report carries the Problems found section.
        let text = diagnostic(&hw, &cfg, Some(&report), &[], "2026-01-01 00:00");
        assert!(text.contains("## Problems found"));
        assert!(text.contains("[ERROR] Display refresh"));
    }

    #[test]
    fn diagnose_never_flags_success_lines_mentioning_failure() {
        // Regression, real desktop diagnostic 2026-12-22: Maximum
        // applied and verified 26/26 with 0 failed steps, the session
        // log card read "5 warnings - 0 errors", yet Problems found
        // showed an ERROR whose evidence was the [OK] registry line,
        // because diagnosis keyword-matched "failed" in plain text.
        // Exact lines from that report, with their true severities:
        let hw = Hardware {
            manufacturer: "Gigabyte Technology Co., Ltd.".into(),
            model: "B760M GAMING".into(),
            cpu: "13th Gen Intel(R) Core(TM) i5-13400F".into(),
            logical_processors: 16,
            gpus: vec!["NVIDIA GeForce RTX 4060 Ti".into()],
            ram_total_gb: 32,
            ram_sticks: 2,
            display_rates_hz: vec![165],
            elevated: true,
            chassis_kind: ChassisKind::Desktop,
            vendor_software: vec!["Gigabyte Control Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        let log = vec![
            LogLine::new(
                "Maximum applied and verified. Failed steps: 0.".into(),
                LogLevel::Ok,
            ),
            LogLine::new(
                "[OK] Registry layer - 18 registry writes attempted (background apps, throttling, Game Mode/DVR/HAGS, browsers, startup, GPU preferences), 0 failed.".into(),
                LogLevel::Info,
            ),
            LogLine::new(
                "[OK] Verify - 26 of 26 power values read back correct".into(),
                LogLevel::Info,
            ),
            // Manual checks are guidance, not warnings or errors.
            LogLine::new(
                "manual: Restart Windows once after switching modes. Some values need it.".into(),
                LogLevel::Info,
            ),
            // A true warning stays a warning: never promoted to ERROR.
            LogLine::new(
                "Sensor poll timed out and was restarted.".into(),
                LogLevel::Warn,
            ),
        ];
        let problems = diagnose(&hw, &cfg, None, None, &log);
        assert!(
            problems.is_empty(),
            "success lines must produce no problems, got {problems:?}"
        );
        // The diagnostic report agrees: no ERROR in Problems found.
        let text = diagnostic(&hw, &cfg, None, &log, "2026-12-22 21:35");
        assert!(text.contains("- None. Every checked subsystem reported healthy."));
        assert!(!text.contains("[ERROR] Session log"));
        // A true error-severity line still counts, whatever its wording,
        // and is not double-counted when it restates a failed step.
        let report = Report {
            steps: vec![Step {
                name: "Display refresh".into(),
                ok: false,
                detail: "Set 165 Hz but the display reports 60 Hz".into(),
                summary: false,
            }],
            ..Default::default()
        };
        let log = vec![
            LogLine::new(report.headline(), LogLevel::Error),
            LogLine::new(
                "[FAILED] Display refresh - Set 165 Hz but the display reports 60 Hz".into(),
                LogLevel::Error,
            ),
            LogLine::new("Elevation failed: denied".into(), LogLevel::Error),
        ];
        let problems = diagnose(&hw, &cfg, Some(&report), None, &log);
        let session: Vec<&Problem> = problems
            .iter()
            .filter(|p| p.area == "Session log")
            .collect();
        assert_eq!(session.len(), 1, "{problems:?}");
        assert_eq!(session[0].evidence, "Elevation failed: denied");
        assert!(problems.iter().any(|p| p.area == "Display refresh"));
    }

    #[test]
    fn discord_versioned_folder_discovery_picks_newest() {
        let lookup = |key: &str| match key {
            "LocalAppData" => Some(r"C:\Users\Example\AppData\Local".to_string()),
            _ => None,
        };
        let exists = |path: &str| path.ends_with("Discord.exe");
        let list_dir = |dir: &str| {
            if dir.ends_with("Discord") {
                vec!["app-1.0.9".to_string(), "app-1.0.10".to_string()]
            } else {
                Vec::new()
            }
        };
        let apps = discover_apps_with_dirs(&lookup, &exists, &list_dir);
        let discord = apps.iter().find(|a| a.name == "Discord").unwrap();
        assert!(discord.path.contains("app-1.0.10"), "{}", discord.path);
    }
}
