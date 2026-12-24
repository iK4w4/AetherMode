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
    pub fn other(self) -> Mode {
        match self {
            Mode::Maximum => Mode::Efficient,
            Mode::Efficient => Mode::Maximum,
        }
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

/// Command-line flag passed to the freshly updated copy. The old copy
/// spawns it, then closes; the new copy must wait for the
/// single-instance mutex to free instead of showing "already
/// running" and leaving the user with nothing when the old window
/// finishes closing. That dead end is exactly what this prevents.
pub const UPDATED_ARG: &str = "--updated";

pub fn is_updated_launch_arg(args: &[String]) -> bool {
    args.iter().any(|a| a.eq_ignore_ascii_case(UPDATED_ARG))
}

/// A relaunch that must wait for the previous copy to release the
/// single-instance mutex: elevated relaunch (must also really be
/// elevated) or the copy spawned by an update install.
pub fn launch_waits_for_previous(args: &[String], elevated: bool) -> bool {
    is_updated_launch_arg(args) || (is_elevated_launch_arg(args) && elevated)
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
/// "13th Gen Intel(R) Core(TM) i7-13700H" -> "i7-13700H".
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
/// "NVIDIA GeForce RTX 4070 Ti Laptop GPU" -> "RTX 4070 Ti".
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
#[cfg(test)]
pub fn classify_current(
    active_plan_name: &str,
    maximum_values_match: bool,
    efficient_values_match: bool,
) -> CurrentMode {
    classify_current_recorded(
        active_plan_name,
        None,
        maximum_values_match,
        efficient_values_match,
    )
}

/// Classify with the snapshot's recorded created-plan GUID as identity:
/// a mode plan the user renamed in Windows is still that mode (values
/// decide Maximum/Efficient vs Mixed), instead of reading Unknown
/// forever. `recorded_mode` is Some only when the active GUID is one
/// the snapshot recorded creating, labelled with that snapshot's mode.
pub fn classify_current_recorded(
    active_plan_name: &str,
    recorded_mode: Option<Mode>,
    maximum_values_match: bool,
    efficient_values_match: bool,
) -> CurrentMode {
    match recorded_mode {
        Some(Mode::Maximum) => {
            return if maximum_values_match {
                CurrentMode::Maximum
            } else {
                CurrentMode::Mixed
            }
        }
        Some(Mode::Efficient) => {
            return if efficient_values_match {
                CurrentMode::Efficient
            } else {
                CurrentMode::Mixed
            }
        }
        None => {}
    }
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
    /// Class-2 copy: Windows 11 exposes a third efficiency class;
    /// absent on Windows 10, skip without failing.
    pub class2: bool,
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
const SUB_BATTERY: &str = "e73a048d-bf27-4f12-9731-8b2076e8891f";
const SUB_MULTIMEDIA: &str = "9596fb26-9850-41fd-ac3e-f7c3c00afd4b";
const SUB_DESKTOP: &str = "0d7dbae2-4294-402a-ba8e-26777e8488cd";
const SUB_NONE: &str = "fea3413e-7e05-4911-9a71-700331f1c294";
const SUB_INTSTEER: &str = "48672f38-7a9a-4bb2-8bf8-3d85be19de4e";
const SUB_IGPU: &str = "44f3beca-a7c0-460e-9df2-bb8b99e0cba6";
const SUB_PRESENCE: &str = "8619b916-e004-4dd8-9b66-dae86f806698";
const SUB_IDLE_RESILIENCY: &str = "2e601130-5351-4d9d-8e04-252966bad054";

/// The full setting table for a mode. Values are the standard set, generalized
/// only where config or hardware demands it (brightness from config, lid and
/// battery rows marked portable-only so a desktop skips them with a reason).
pub fn power_settings(mode: Mode, cfg: &Config) -> Vec<PowerSetting> {
    // Smart + safe rule: every value earns its place, and AC/DC differ.
    // Maximum is full performance plugged in, bounded on battery so it
    // cannot cook in a bag or drain flat. Efficient saves where it pays
    // (boost heat, refresh, brightness, idle timers) without stacking
    // every cripple at once: one boost lever per power source, EPP never
    // pinned to an extreme on AC, responsiveness kept.
    let max = mode == Mode::Maximum;
    // (ac, dc) pairs.
    let cpu_max = (100, 100);
    let boost = if max { (2, 1) } else { (1, 0) };
    let epp = if max { (0, 25) } else { (50, 75) };
    let park_e = if max { (100, 50) } else { (25, 25) };
    let park_p = if max { (100, 50) } else { (25, 0) };
    let hetero = if max { (0, 0) } else { (4, 4) };
    // Soft park latency, in microseconds: the anticipated
    // execution latency at which a soft-parked core may be
    // used by the scheduler. Above zero, some parked cores
    // can be selected as soft-parked; zero disables soft
    // parking. The plain Windows default is 0 in every
    // built-in plan, while provisioned systems store 10 or
    // 1000. Maximum keeps 0 on both sources, so a parked
    // core is never handed work until it is properly
    // unparked and a leftover large value can never put
    // latency-sensitive work on a parked core. Efficient
    // uses the provisioned 1000 on both sources, so work
    // that can tolerate a millisecond may use a soft-parked
    // core instead of paying to unpark another core where
    // each wake costs charge. Never above the provisioned
    // 1000. Hidden setting; drift treats an absent row as
    // skipped with a reason, never permanent drift. Applies
    // on desktops too.
    let soft_park_latency = if max { (0, 0) } else { (1000, 1000) };
    let sched = if max { (2, 2) } else { (4, 4) };
    // Short-running threads are the latency-sensitive bursts (input, UI,
    // brief wake-ups), separate from the long-running policy above:
    // 2 Prefer performant, 4 Prefer efficient. Maximum prefers fast
    // cores on both sources. Efficient still prefers fast cores plugged
    // in, so the machine stays snappy while long work runs on efficient
    // cores, and prefers efficient cores on battery, so a brief burst
    // does not wake a parked performance core for milliseconds of work.
    // Exclusive policies (1/3) are never used: every core stays
    // available when real load arrives. Inert on single-class CPUs;
    // drift treats an absent row as skipped with a reason.
    let short_sched = if max { (2, 2) } else { (2, 4) };
    let cool = if max { (1, 1) } else { (0, 0) };
    let boost_pol = if max { (100, 50) } else { (25, 0) };
    // Maximum timers are the user's choice per power source, as
    // Windows itself stores them. Plugged in they are never by
    // default (0): screen and sleep are independent timers, as in
    // Windows Settings, so a desktop or docked laptop can blank the
    // panel or sleep after a long idle without giving up Maximum
    // while it works. On battery the choice lives inside the old
    // guardrail: sleep 5-30 minutes and screen 1-10, defaults the
    // old fixed 30 and 10, so Maximum on battery can end idle time
    // sooner but can never sleep later, blank later or never sleep,
    // whatever the plugged-in choice is, and a bagged machine
    // cannot drain or heat.
    // Efficient timers are chosen per power source, as Windows itself
    // stores them (separate plugged-in and battery screen and sleep
    // values): defaults keep the old derived pair exactly (sleep 30
    // plugged in / 15 on battery, screen 10 / 5), and a config from
    // before these fields derives the plugged-in values exactly as
    // the old table computed them, so nothing changes until a slider
    // moves. Never is not offered in Efficient on either source: the
    // mode's promise is that idle time ends in screen-off and sleep.
    let standby = if max {
        (
            cfg.maximum_standby_minutes * 60,
            cfg.maximum_standby_battery_minutes * 60,
        )
    } else {
        (
            cfg.efficient_standby_plugged_minutes * 60,
            cfg.efficient_standby_minutes * 60,
        )
    };
    let monitor = if max {
        (
            cfg.maximum_monitor_minutes * 60,
            cfg.maximum_monitor_battery_minutes * 60,
        )
    } else {
        (
            cfg.efficient_monitor_plugged_minutes * 60,
            cfg.efficient_monitor_minutes * 60,
        )
    };
    // Disk spin-down only pays on spinning disks and costs wake latency;
    // a short timer is wear for nothing, so the floor is minutes, not 60 s.
    let disk = if max { (0, 0) } else { (600, 300) };
    // Disk burst ignore time, in seconds: the period of
    // inactivity Windows may ignore when attempting to
    // aggressively power down the disk; 0 means do not
    // ignore disk activity. Balanced ships 0 plugged in
    // and 30 on battery. Maximum never spins the disk
    // down at all (timeout 0 on both sources), so it
    // ignores nothing on either source and a leftover
    // large value can never change how activity counts
    // if the timeout is ever set. Efficient mirrors the
    // Balanced pair exactly with its 600/300 second
    // timeouts: nothing ignored plugged in, the shipped
    // 30 second allowance on battery, never more, so
    // aggressive spin-down stays bounded and a leftover
    // value of minutes or hours is capped. Hidden
    // setting; drift treats an absent row as skipped
    // with a reason, never permanent drift. Applies on
    // desktops too.
    let disk_burst_ignore = if max { (0, 0) } else { (0, 30) };
    // Disk maximum power level, in percent: the ceiling
    // on the power level the disk may use while active.
    // Real powercfg dumps show 100 on both sources, the
    // top of the 0-100 range. Both modes keep 100: a
    // leftover lowered ceiling would cap storage speed
    // under real work in Maximum, and in Efficient it
    // is still the wrong saving, because slower active
    // storage only stretches the work out; Efficient
    // saves when the disk is idle, through the timeout
    // and link rows, not by capping it while it works.
    // Hidden setting; drift treats an absent row as
    // skipped with a reason, never permanent drift.
    // Applies on desktops too.
    let disk_max_power = (100, 100);
    // Hibernate follows a chosen Maximum sleep timer the same way it
    // follows Efficient's: half an hour after standby, at least an
    // hour, so a machine left sleeping plugged in stops draining.
    // With no Maximum sleep timer chosen it stays never plugged in.
    let hibernate = if max {
        (
            if standby.0 == 0 {
                0
            } else {
                (standby.0 + 1800).max(3600)
            },
            (standby.1 + 1800).max(3600),
        )
    } else {
        ((standby.0 + 1800).max(3600), (standby.1 + 1800).max(3600))
    };
    // Lid: do-nothing only plugged in (docked/external screen). On
    // battery a closed lid always sleeps: heat in a bag is the risk.
    let lid = if max { (0, 1) } else { (1, 1) };
    // Energy Saver: never on AC. Maximum only as a low-battery guard
    // at the level chosen in Settings, 20% by default and clamped to
    // 10-30%: Windows offers 10-50% presets between Never and Always,
    // and Maximum keeps the late end of that range, so it never gives
    // up the last-charge saving and never starts saving while plenty
    // of charge remains. Efficient starts at its own chosen level,
    // half charge by default, bounded to the full 10-50% preset range.
    let es = if max {
        (0, cfg.maximum_energy_saver_percent)
    } else {
        (0, cfg.efficient_energy_saver_percent)
    };
    // Low battery warning level, chosen in Settings, same in both
    // modes: 10% by default, and the 10-30% clamp means it can only
    // ever warn earlier than the old fixed level, never later, so the
    // reserve (7%) and critical (5%) steps below it never move.
    let low_battery = (
        cfg.low_battery_warning_percent,
        cfg.low_battery_warning_percent,
    );
    // Brightness is chosen per power source, as Windows itself stores
    // it: Maximum plugged in and on battery, Efficient plugged in and
    // on battery. Defaults keep the old pair exactly (Maximum 100/80,
    // Efficient 60/45); a config from before these fields derives the
    // new values from the old ones, so nothing changes until the user
    // moves a slider. The 10% floor in validate keeps a panel readable.
    let bright = if max {
        (cfg.maximum_brightness, cfg.maximum_brightness_battery)
    } else {
        (cfg.efficient_brightness_plugged, cfg.efficient_brightness)
    };
    // Devices: full speed plugged in where latency is felt; moderate
    // saving on battery, never maximum saving (wake latency, drops).
    let usb = if max { (0, 1) } else { (1, 1) };
    // USB 3 link power (U1/U2 idle states): off plugged in for Maximum so
    // storage, audio and input links never drop or stutter; minimum saving
    // where power matters, moderate only for Efficient on battery. Never
    // maximum saving: aggressive link timeouts are a classic source of
    // USB disconnects, and the saving over moderate is small.
    let usb3_link = if max { (0, 1) } else { (1, 2) };
    // Hub selective suspend timeout, in milliseconds: how long a USB
    // hub must be idle before it may suspend, where selective suspend
    // above is enabled. A near-immediate timeout suspends a hub in
    // every brief gap between bursts, and a suspended upstream hub can
    // idle every device behind it, so audio, input and storage behind
    // a dock or hub pay wake latency or drop. Maximum waits 5 seconds
    // plugged in (inert while selective suspend is off there, and safe
    // if it is ever turned on) and 1 second on battery, so bursty
    // work never pays a hub wake between short pauses. Efficient waits
    // 1 second plugged in and 100 ms on battery, so the saving arrives
    // promptly without suspending on every brief gap. Zero is never
    // used: sources disagree on whether it means immediate or never,
    // so the timeout stays an explicit, bounded wait in both modes.
    let usb_hub_timeout = if max { (5000, 1000) } else { (1000, 100) };
    let pcie = if max { (0, 1) } else { (1, 1) };
    let wifi = if max { (0, 1) } else { (1, 2) };
    // Wake timers: important-only on AC (updates still land), off on
    // battery so nothing wakes the machine in a bag.
    let wake = (2, 0);
    // Unattended sleep: after a wake nobody is sitting at (update, wake
    // timer, lock screen), Windows re-sleeps on this hidden timer, often
    // 2 minutes by default, cutting the work that woke it. Maximum on AC
    // never re-sleeps, matching its never-sleep standby. On battery both
    // modes return to sleep in 5 minutes, so a wake in a bag cannot drain
    // or heat for long, while still giving the waking task time to finish.
    // Efficient on AC allows 10 minutes, then sleeps: nobody is present.
    let unattended = if max { (0, 300) } else { (600, 300) };
    // Execution Required request timeout, in seconds: in the
    // Desktop Activity Moderator phase of Modern Standby, an
    // app holding an execution-required power request keeps
    // the system from the deepest standby state, and Windows
    // waits this long for the request to drop before moving
    // on. Zero disables such requests entirely, so started
    // background work is cut at once; the all-ones value
    // waits indefinitely. Windows ships indefinite plugged
    // in and 300 seconds on battery. Maximum keeps that pair
    // exactly, so work an app explicitly asked to finish in
    // standby is never cut plugged in, and gets the shipped
    // five minutes on battery. Efficient bounds the wait,
    // 600 seconds plugged in and 120 on battery, so a stuck
    // or forgotten request can never hold the machine out of
    // deep standby for hours draining and heating, while
    // real work still gets minutes to finish. Zero is never
    // used. Only Modern Standby systems expose the row;
    // drift treats an absent row as skipped with a reason,
    // never permanent drift. Desktops with Modern Standby
    // get the row too.
    let exec_request = if max { (u32::MAX, 300) } else { (600, 120) };
    // Idle dim: halfway to screen-off, derived from the monitor timeout so
    // the dim always lands before the panel turns off, never after it.
    // Where the screen never turns off (Maximum on AC) there is no dim
    // either: a gaming or photo session is never dimmed under the user.
    // The dim level is an absolute brightness percentage, as Windows
    // stores it, not a share of the current level: Efficient on battery
    // uses the level chosen in Settings, 40% by default and bounded to
    // 20-60%, so it is never near-black and never so high the dim saves
    // nothing. Every dim value is also capped 5 points below the normal
    // brightness for that source (floor 10%), so a dim can never sit
    // above the level the user chose and brighten an idle screen, which
    // the old fixed 40% did when Efficient brightness was set lower.
    let dim_after = (
        if monitor.0 == 0 { 0 } else { monitor.0 / 2 },
        if monitor.1 == 0 { 0 } else { monitor.1 / 2 },
    );
    let dim_cap = |normal: u32| normal.saturating_sub(5).max(10);
    let dim_level = if max {
        (50.min(dim_cap(bright.0)), 50.min(dim_cap(bright.1)))
    } else {
        (
            50.min(dim_cap(bright.0)),
            cfg.efficient_dimmed_brightness_percent
                .min(dim_cap(bright.1)),
        )
    };
    // Hybrid sleep writes RAM to disk, then sleeps: plugged in, a power
    // cut during sleep still restores the session, and the machine is
    // sitting still while it writes. On battery it stays off, so closing
    // the lid sleeps at once with no long disk write, and the battery
    // plus critical-charge hibernate already guard the session.
    let hybrid_sleep = (1, 0);
    // Sleep with remote files open: both values block automatic
    // sleep while a remote network file has been updated since it
    // was opened, so changed work is never slept over. Off (0)
    // blocks it for any open remote file outside the offline
    // cache; On (1) also allows sleep when the open files are
    // unchanged since opening. Maximum keeps Off on both
    // sources, so a shared-folder session is never cut by the
    // idle timer. Efficient keeps Off plugged in and uses On on
    // battery, where an unchanged file someone left open on a
    // share should not hold the machine awake and drain charge;
    // a changed file still blocks sleep. Hidden setting; drift
    // treats an absent row as skipped with a reason, never
    // permanent drift. Applies on desktops too.
    let remote_open_sleep = if max { (0, 0) } else { (0, 1) };
    // Buttons: a short press sleeps in both modes, on AC and battery. An
    // accidental press can never shut the machine down or cut the session;
    // a real shutdown stays one deliberate click away in the Start menu.
    // The sleep button, where the keyboard has one, only ever sleeps.
    let button_sleep = (1, 1);
    // Forced shutdown guardrail: 0 normal, 1 forced. It only
    // matters if a power-button (or lid) action is ever set to
    // Shut Down, which these modes never do: the buttons sleep.
    // A leftover forced value would then close open documents
    // without saving on that press. Off in both modes on both
    // sources, so any button shutdown that ever happens is a
    // normal one that lets apps save or prompt. Hidden setting;
    // drift treats an absent row as skipped with a reason,
    // never permanent drift. Applies on desktops too.
    let forced_shutdown = (0, 0);
    // Start menu power button: 0 Sleep, 1 Hibernate,
    // 2 Shut down. The physical buttons above only sleep,
    // so the deliberate Start menu click is the one real
    // shutdown path, and it must actually shut down. A
    // leftover Sleep or Hibernate value (a real powercfg
    // dump shows Sleep on both sources) would leave a
    // machine the user believes is off merely sleeping,
    // draining and heating in a bag. Shut down in both
    // modes on both sources; with forced shutdown off
    // above it is a normal shutdown that lets open
    // documents save or prompt. Hidden setting; drift
    // treats an absent row as skipped with a reason,
    // never permanent drift. Applies on desktops too.
    let start_button = (2, 2);
    // Disconnected Standby Mode: 0 Normal, 1 Aggressive.
    // A real powercfg /qh dump ships Normal on both
    // sources. Both modes keep Normal: a leftover
    // Aggressive value from a previous tweak would make
    // disconnected standby behave more aggressively than
    // Windows ships it, in ways neither mode asked for,
    // while Efficient already saves through its sleep,
    // hibernate and wake timers, which are bounded and
    // predictable. Hidden setting; drift treats an
    // absent row as skipped with a reason, never
    // permanent drift. Applies on desktops too.
    let disconnected_standby = (0, 0);
    // Power plan type (personality): 0 Power saver,
    // 1 High performance, 2 Balanced, in no subgroup.
    // Every plan carries a personality that tells
    // Windows, drivers and apps its overall savings
    // behavior, and derived defaults follow it.
    // Both AetherMode schemes are duplicated from
    // Balanced, and Microsoft allows only Balanced or
    // Balanced-derived plans on Modern Standby
    // machines, so both modes keep the Balanced
    // personality on both sources: a leftover
    // High performance or Power saver label can never
    // make drivers and apps apply derived defaults
    // that fight the mode, and the explicit rows in
    // this table, not the label, do the performance
    // and the saving. Hidden setting; drift treats
    // an absent row as skipped with a reason, never
    // permanent drift. Applies on desktops too.
    let plan_type = (2, 2);
    // IO coalescing timeout, in milliseconds, in the Idle
    // Resiliency subgroup: how long pending IO work may be
    // stored up and completed together instead of waking
    // the machine for each piece, so standby can stay in
    // its deepest idle longer. Windows ships 0 plugged in
    // and 60000 on battery. Both modes keep 0 plugged in,
    // so no IO is ever deferred while power is free.
    // Efficient keeps the shipped 60 seconds on battery,
    // where batching background IO is a real saving and
    // nothing the user is waiting on runs in standby.
    // Maximum bounds the battery wait to 10 seconds, so
    // background sync and IO still complete promptly on
    // battery, and a leftover value far above the shipped
    // minute can never hold work back in either mode.
    // Hidden setting; drift treats an absent row as
    // skipped with a reason, never permanent drift.
    // Applies on desktops too.
    let io_coalescing = if max { (0, 10000) } else { (0, 60000) };
    // Lid open: turn the display on in both modes, on AC and battery.
    // Opening the lid is the clearest "I am back" signal there is; a
    // leftover do-nothing value leaves a black screen that looks like
    // a dead machine and forces a button press. It is the Windows
    // default, it cannot wake a closed lid in a bag, and sign-in on
    // wake still guards the session. Portable-only; drift treats an
    // absent row (no lid switch) as skipped with a reason.
    let lid_open = (1, 1);
    // Adaptive brightness follows an ambient light sensor, where the
    // machine has one. Maximum keeps it off on both sources, so the
    // chosen brightness stays exact for games and photo work and no
    // sensor fights the plan value. Efficient enables it on battery
    // only: a dark room then dims the panel and saves charge, while
    // plugged in at a desk the brightness stays predictable. Machines
    // without a light sensor may not expose the row at all; drift
    // treats an absent row as skipped, never permanent drift.
    let adaptive_brightness = if max { (0, 0) } else { (0, 1) };
    // Advanced Color quality bias: 0 battery life, 1 visual
    // quality, for Advanced Color capable displays (HDR /
    // wide-gamut panels). Maximum biases to visual quality
    // on both sources, so colour work and HDR video never
    // sit in a leftover battery-life bias. Efficient keeps
    // visual quality plugged in and biases to battery life
    // only on battery, where the panel pipeline is a steady
    // drain. Desktops get the row too: an external Advanced
    // Color monitor is governed by the AC value. Hidden
    // setting; drift treats an absent row (no Advanced
    // Color display path) as skipped with a reason, never
    // permanent drift.
    let advanced_color_bias = if max { (1, 1) } else { (1, 0) };
    // Presence inattentive dim, in seconds: where a human
    // presence sensor reports the user looking away, the
    // display dims after this long. The Windows default is
    // 5 seconds, which dims while reading notes, checking a
    // second screen or watching a scene the sensor misreads.
    // Maximum waits 30 seconds plugged in and 15 on battery,
    // so a brief look away never dims work, while a truly
    // inattentive screen still dims. Efficient waits 15
    // seconds plugged in and keeps the Windows 5 seconds on
    // battery, where the panel is a steady drain. Zero is
    // never used: it stops the dimming entirely and would
    // defeat adaptive dimming the user turned on. Only
    // machines with a presence sensor expose the row;
    // drift treats an absent row as skipped with a reason,
    // never permanent drift. Desktops with a sensor get
    // the row too.
    let presence_dim = if max { (30, 15) } else { (15, 5) };
    // Presence display timeout: seconds of looking away
    // before the sensor turns the display fully off, the
    // step after the dim above. It always lands well after
    // the dim timeout, so the screen dims as a warning long
    // before it goes dark, and a long look at notes or a
    // second screen never blanks work. Maximum waits 120 s
    // plugged in and 60 s on battery; Efficient waits 60 s
    // plugged in and 30 s on battery, where a lit panel
    // nobody is watching is pure drain. Zero is never used:
    // its meaning is not documented, so it could defeat the
    // feature or blank instantly. Only machines with a
    // presence sensor expose the row; drift treats an
    // absent row as skipped with a reason, never permanent
    // drift. Desktops with a sensor get the row too.
    let presence_display = if max { (120, 60) } else { (60, 30) };
    // Presence away timeouts: seconds after the sensor
    // reports the user not present at all, as opposed to
    // present but looking away above. Nobody is there, so
    // both steps land sooner than the inattentive pair,
    // but the dim still warns well before the display
    // goes dark in case the sensor misread a still user.
    // Away dim: Maximum 15 s plugged in, 10 s on battery;
    // Efficient 10 s plugged in, 5 s on battery. Away
    // display off: Maximum 60/30, Efficient 30/15. Zero
    // is never used for either, so a feature the user
    // turned on is never defeated or made instant. Only
    // machines with a presence sensor expose the rows;
    // drift treats absent rows as skipped with a reason,
    // never permanent drift. Desktops with a sensor get
    // the rows too.
    let presence_away_dim = if max { (15, 10) } else { (10, 5) };
    let presence_away_display = if max { (60, 30) } else { (30, 15) };
    // Video playback has two levers. Quality bias: 0 power-saving,
    // 1 performance. When playing video: 0 optimize quality,
    // 1 balanced, 2 optimize power savings. Maximum keeps the
    // performance bias everywhere and full quality plugged in,
    // stepping only to balanced on battery. Efficient keeps the
    // performance bias plugged in with a balanced pipeline, and
    // only on battery uses both saving levers, where a long video
    // is exactly the load that drains a charge. Desktops get these
    // rows too: playback quality is not a battery-only concern.
    let video_bias = if max { (1, 1) } else { (1, 0) };
    let video_playing = if max { (0, 1) } else { (1, 2) };
    // Desktop background slideshow: 0 available, 1 paused. This row
    // never turns a slideshow on; it only decides whether one the
    // user already chose may rotate. Maximum leaves it available on
    // both sources, so a chosen slideshow is never silently frozen.
    // Efficient pauses it on battery only, where periodic wallpaper
    // changes are background churn with no work value, and leaves it
    // available plugged in. Desktops get the row too: the AC value
    // is the one that governs there.
    let slideshow = if max { (0, 0) } else { (0, 1) };
    // When sharing media: 0 allow the computer to sleep, 1 prevent
    // idling to sleep, 2 allow Away Mode. Maximum plugged in prevents
    // idle sleep, so streaming or sharing to another screen is never
    // cut mid-session. On battery both modes allow sleep: a sharing
    // request must never keep a closed, bagged machine awake draining
    // and heating. Efficient allows sleep on AC too, so an idle
    // machine still sleeps on schedule; sharing without interruption
    // is what Maximum is for. Away Mode is never used: it is a legacy
    // half-awake state with surprising display and fan behaviour.
    let media_sharing = if max { (1, 0) } else { (0, 0) };
    // Console lock display off timeout: how long the lock screen stays
    // lit after Windows+L, in seconds, 0 = never. It is separate from
    // the monitor timeout, so even Maximum on AC, where an unlocked
    // session never blanks, would otherwise leave a locked screen lit
    // for as long as a previous tweak set. Nobody is using a locked
    // machine: Maximum plugged in keeps the lock screen readable for
    // 5 minutes, then turns it off. On battery, and in Efficient on
    // both sources, it is the 60-second Windows default. Never 0:
    // a permanently lit lock screen wastes power, wears the panel,
    // and shows clock and notifications to anyone walking past.
    let lock_display = if max { (300, 60) } else { (60, 60) };
    // AHCI link power management for SATA disks: 0 Active (no link
    // saving), 1 HIPM (host-initiated), 2 HIPM+DIPM (host and device).
    // Maximum plugged in stays Active, so a SATA SSD or HDD never pays
    // a link wake-up delay mid-work. On battery, and in Efficient on
    // AC, HIPM lets the controller drop an idle link. Only Efficient
    // on battery adds DIPM, where the saving is worth it. The deeper
    // Lowest/DEVSLP state some systems expose is never used: its slow
    // wake is a known source of storage stalls. NVMe drives do not
    // use this row; drift treats an absent row as skipped with a
    // reason, never permanent drift.
    let ahci_link = if max { (0, 1) } else { (1, 2) };
    // AHCI adaptive idle, in milliseconds: how long the SATA link must
    // be idle before it may drop from the shallow partial state to the
    // deeper slumber state, where HIPM or DIPM above is enabled. Zero
    // means only the partial state is used and slumber never happens;
    // a small nonzero value slumbers almost at once, and slumber wake
    // is the slow, stall-prone step on some SATA SSDs. Maximum plugged
    // in is Active above, and zero here keeps even a later HIPM change
    // to partial only. Maximum on battery waits 1000 ms of true idle
    // before slumber, so bursty storage work never pays the slumber
    // wake between short pauses, while a truly idle link still
    // slumbers within a second. Efficient waits 100 ms on both
    // sources, so the saving arrives promptly without slumbering on
    // every brief gap between I/O. Sources disagree on the shipped
    // default, so no default is claimed; the values follow the
    // documented semantics and stay far below the 300000 ms maximum.
    // NVMe-only machines may not expose the row; drift treats an
    // absent row as skipped with a reason, never permanent drift.
    let ahci_adaptive = if max { (0, 1000) } else { (100, 100) };
    // NVMe idle timeouts, in milliseconds: how long the drive must be
    // idle before Windows moves it toward a non-operational power
    // state. Windows Balanced defaults are primary 200 AC / 100 DC
    // and secondary 2000 AC / 1000 DC, so an NVMe drive can start
    // sleeping a tenth of a second after the last I/O, and bursty
    // work pays the wake latency again and again. Maximum waits
    // longer before idling (primary 1000 AC / 200 DC, secondary
    // 5000 AC / 2000 DC), so short pauses between bursts stay fast,
    // while a truly idle drive still sleeps within seconds and heat
    // stays bounded. Efficient keeps the Windows defaults exactly:
    // the saving is real and the wake cost is the accepted price.
    // Zero is never used: sources disagree on whether it disables
    // idle power management or evaluates at once, and neither is
    // wanted. SATA-only machines and vendor NVMe drivers may not
    // expose these rows; drift treats an absent row as skipped
    // with a reason, never permanent drift.
    let nvme_primary = if max { (1000, 200) } else { (200, 100) };
    let nvme_secondary = if max { (5000, 2000) } else { (2000, 1000) };
    // NVMe transition latency tolerance, in milliseconds: once a drive
    // has been idle past the timeouts above, Windows may move it to the
    // lowest non-operational state whose entry plus exit latency fits
    // this budget, so the budget decides how deep it may sleep and how
    // long the first I/O after idle waits. Windows Balanced defaults
    // are primary 15 AC / 50 DC and secondary 100 / 100; Power Saver
    // widens them to 100 / 200 and 200, which lets a drive pick a deep
    // state whose wake shows up as stutter after every short pause.
    // Maximum caps primary at 15 on both sources and secondary at 50,
    // so only shallow states are chosen and wake stays quick, without
    // the High Performance 0 that blocks non-operational states
    // entirely and keeps the drive burning idle power. Efficient keeps
    // the Balanced defaults exactly, where the deeper saving pays.
    // SATA-only machines and vendor NVMe drivers may not expose these
    // rows; drift treats an absent row as skipped with a reason.
    let nvme_primary_latency = if max { (15, 15) } else { (15, 50) };
    let nvme_secondary_latency = if max { (50, 50) } else { (100, 100) };
    // NVMe idle background work (NOPPME): 0 Off, 1 On. In a
    // non-operational idle state no I/O is processed, and
    // permissive mode lets the controller briefly exceed that
    // state's power cap, up to the last operational state, to
    // run its own background work such as trim and garbage
    // collection. Windows ships On plugged in in every built-in
    // plan, and the bit is observed clear on battery. Both
    // modes keep that pair exactly: plugged in, drive
    // maintenance finishes while idle instead of competing
    // with returning work, and a leftover Off can never defer
    // it indefinitely; on battery the idle cap is never
    // exceeded, so a sleeping drive cannot spend charge above
    // its idle budget in a bag. SATA-only machines and vendor
    // NVMe drivers may not expose the row; drift treats an
    // absent row as skipped with a reason, never permanent
    // drift. Applies on desktops too.
    let nvme_noppme = (1, 0);
    // Away Mode is a legacy half-awake state: screen off, audio muted,
    // input blocked, but the machine still running. If the policy
    // allows it, a program can request it and the machine that looks
    // asleep is not, draining and heating where real sleep would not.
    // Both modes disable the policy on both sources, so sleep always
    // means sleep. Work that must keep running uses the normal
    // keep-awake paths instead, which stay visible and honest.
    let away_mode = (0, 0);
    // Prompt for password on resume: 0 returns straight to the desktop,
    // 1 returns to the secure desktop and asks for sign-in. It is the
    // Windows default on desktop editions, but a previous tweak or plan
    // can leave it off, so waking from sleep in a cafe, office or bag
    // hands an open session to whoever opened the lid. Both modes keep
    // it on, on both sources: performance and saving never need an
    // unlocked wake, and the sign-in the user already set up (PIN,
    // fingerprint, face or password) is what gets asked for.
    let password_on_wake = (1, 1);
    // Allow standby states: 0 makes ACPI S1/S2/S3 unavailable, 1 makes
    // them available. A previous tweak or plan can leave this off, and
    // then every sleep request the modes rely on (lid close, standby
    // timeout, power button) cannot use real sleep at all and falls
    // back to slow hibernate-only behaviour. Both modes keep it on, on
    // both sources: the timers above decide when the machine sleeps,
    // this row only guarantees sleep exists to enter. Machines using
    // Modern Standby may not expose the row; drift treats an absent
    // row as skipped with a reason, never permanent drift.
    let allow_standby = (1, 1);
    // Adaptive display idle timeout: 0 never extends the display
    // timeout, 1 lets Windows extend it when input arrives shortly
    // after the screen turned off, which proves the user is still
    // there and was only reading or thinking. Maximum enables it on
    // both sources, and Efficient plugged in too, so a present user
    // is not fought by repeated blanking. Efficient on battery keeps
    // the timeout exact: the panel is the biggest battery cost, and
    // the chosen screen-off time should mean what it says. Desktops
    // get the row too; drift treats an absent row as skipped with a
    // reason, never permanent drift.
    let adaptive_display = if max { (1, 1) } else { (1, 0) };
    // App keep-awake requests: 0 ignores them, 1 accepts them. A
    // system-required request is how a download, render, backup or
    // stream says work is in progress and idle sleep must wait; a
    // display-required request is how a video player or presentation
    // keeps the screen from dimming or turning off mid-playback. A
    // previous tweak can leave either policy off, and then the timers
    // above cut work and playback the user explicitly started, in
    // both modes. Both modes accept both requests on both sources:
    // the request ends with the work, and the timers still govern
    // every idle minute nobody asked to keep.
    let app_keep_awake = (1, 1);
    // Processor performance autonomous mode: 0 lets operating system
    // algorithms determine the target performance state, 1 lets the
    // processor determine it autonomously (hardware P-states). On
    // systems with the newer CPPC interface the energy performance
    // preference above is only programmed while autonomous mode is
    // enabled, so a previous tweak that disabled it silently neuters
    // the EPP rows in both modes and leaves frequency scaling to the
    // slower OS algorithm. Both modes keep it enabled on both
    // sources: the EPP and boost values still decide how far the
    // processor leans toward performance or saving, this row only
    // guarantees the fast hardware path those values act through.
    // Machines without hardware P-states may not expose the row, and
    // platforms that support only one mode ignore it; drift treats
    // an absent row as skipped with a reason, never permanent drift.
    let autonomous_mode = (1, 1);
    // Autonomous activity window, in microseconds: how long the
    // processor observes utilization before deciding its performance
    // state on the hardware path above. Longer values make it less
    // sensitive to short spikes and dips. Maximum plugged in uses a
    // short 10 ms window, so a real burst is answered at once instead
    // of being averaged away, and a leftover window of seconds can
    // never leave the processor reacting late. On battery, and in
    // Efficient plugged in, the window is 30 ms, the value observed
    // on shipping hardware, so brief spikes do not buy heat.
    // Efficient on battery doubles it to 60 ms, where smoothing over
    // brief bursts saves charge and the steady preference still
    // governs sustained work. Zero is never used: its meaning is not
    // documented, so the window stays explicit and bounded. Inert
    // without the newer CPPC interface; drift treats an absent row
    // as skipped with a reason, never permanent drift.
    let autonomous_window = if max { (10000, 30000) } else { (30000, 60000) };
    // Performance increase/decrease thresholds, in percent busy: the
    // OS-managed ramp for systems where autonomous mode above does not
    // apply (no hardware P-states, or a platform that ignores it).
    // Microsoft documents these rows as not applicable on autonomous
    // systems, so there they are inert and the hardware path governs;
    // where the OS does pick the state, a leftover tweak must not leave
    // the ramp sluggish or pinned. Maximum plugged in uses the client
    // sustained-profile pair (increase 30, decrease 10): real load ramps
    // up early and the state is held until the core is nearly idle.
    // On battery the pair steps to 60/30, and Efficient uses 60/40
    // plugged in and 75/50 on battery, so brief bursts do not buy heat
    // and idle periods step down sooner. The decrease threshold always
    // sits well below the increase threshold: that gap is the
    // hysteresis that stops the state oscillating around one load level.
    let perf_inc = if max { (30, 60) } else { (60, 75) };
    let perf_dec = if max { (10, 30) } else { (40, 50) };
    // Performance increase/decrease policy: how far one ramp step moves
    // when a threshold above is crossed, on the same OS-managed path.
    // Increase: 0 Ideal (straight to the calculated state), 1 Single
    // (one state closer), 2 Rocket (highest state), 3 IdealAggressive
    // (ideal, biased toward responsiveness). Decrease: 0 Ideal,
    // 1 Single, 2 Rocket (lowest state). Maximum plugged in increases
    // IdealAggressive, so bursts are answered fast without Rocket
    // pinning the highest state on every ramp, and decreases Single,
    // so clocks step down gently instead of dropping away under work
    // that is about to return. On battery Maximum returns to Ideal in
    // both directions. Efficient increases Ideal plugged in and
    // Single on battery, so a brief burst buys one step, not a jump,
    // and decreases Ideal on both sources. Rocket is never used in
    // either direction: straight to the extreme is heat going up and
    // stutter coming down. Inert on autonomous systems, like the
    // thresholds; drift treats absent rows as skipped with a reason.
    let perf_inc_pol = if max { (3, 0) } else { (0, 1) };
    let perf_dec_pol = if max { (1, 0) } else { (0, 0) };
    // Ramp timing, the third leg beside the thresholds and policies
    // above: Windows re-evaluates the OS-managed performance state and
    // core parking every time-check interval (milliseconds), and the
    // increase/decrease times are the minimum spacing between two
    // steps, counted in those intervals. A leftover latency tweak can
    // leave the interval at 2000 or 5000 ms, and then every ramp and
    // unpark decision waits seconds, silently undoing the thresholds
    // and policies; the Power Saver defaults (200 ms interval, increase
    // time 3) space increases 600 ms apart. Maximum checks every 15 ms
    // plugged in (the High performance default) and 30 ms on battery,
    // increases at most one interval apart, and holds two intervals
    // before stepping down plugged in, so brief dips do not drop clocks
    // under returning work. Efficient checks every 30 ms and spaces
    // increases two intervals apart on battery, so a burst still ramps
    // within 60 ms while brief spikes buy less heat. No spacing in
    // either mode exceeds 60 ms. Inert on autonomous systems, where
    // the hardware path governs; drift treats absent rows as skipped.
    let perf_check = if max { (15, 30) } else { (30, 30) };
    let perf_inc_time = if max { (1, 1) } else { (1, 2) };
    let perf_dec_time = if max { (2, 1) } else { (1, 1) };
    // Performance history count: how many time-check intervals
    // Windows averages when it calculates processor utility for
    // the ramp decisions above (1 to 128 intervals, hidden; the
    // class-1 copy carries the same values). Windows ships 1 in
    // every built-in plan on both sources, so utility is the
    // latest interval only. A leftover large count averages a
    // burst away: at the 30 ms check interval, 128 intervals is
    // almost four seconds of history, and real load crosses the
    // increase threshold seconds late, silently undoing the
    // thresholds, policies and timing above. Maximum keeps 1 on
    // both sources, so a burst is seen at the next check.
    // Efficient keeps 1 plugged in and averages 3 intervals on
    // battery (90 ms at its 30 ms check), so a spike shorter
    // than that does not buy heat, while real load still crosses
    // within a tenth of a second. The averaged window never
    // exceeds 90 ms in either mode. The class-1 copy is marked,
    // so non-hybrid CPUs skip it with a reason; drift treats an
    // absent base row as skipped with a reason, never drift.
    let perf_history = if max { (1, 1) } else { (1, 3) };
    // Idle-state thresholds, in percent idleness: a core is promoted to
    // a deeper idle state once its idleness rises above the promote
    // threshold, and demoted back to a lighter state once idleness
    // falls below the demote threshold. Windows defaults are promote
    // 60/60 and demote 40/40 for High performance, 60/40 and 40/20 for
    // Balanced, 40/40 and 20/20 for Power saver, so a higher pair means
    // shallower idle and a faster wake. Maximum plugged in keeps the
    // High performance pair, so a briefly idle core does not sink deep
    // and pay wake latency on the next burst; on battery it steps
    // halfway toward Balanced. Efficient uses the halfway pair plugged
    // in and the Balanced battery pair on battery, so idle cores sink
    // deeper where the saving pays. The Power saver pair is never
    // used, and promote always sits 20 points above demote: that gap
    // is the hysteresis that stops a core bouncing between states.
    // Idle states themselves stay enabled by the guardrail below;
    // these rows only set how readily a core enters and leaves them.
    let idle_promote = if max { (60, 50) } else { (50, 40) };
    let idle_demote = if max { (40, 30) } else { (30, 20) };
    // Core parking increase/decrease times, in performance time check
    // intervals: the minimum spacing before Windows may unpark more
    // cores, and before it may park more cores. Windows defaults space
    // unparking about 90 to 105 ms apart (Balanced 3 intervals at 30 ms,
    // High performance 7 at 15 ms) and parking about 300 ms apart
    // (Balanced 10, High performance 20), so the counts only mean
    // anything beside the check interval above. Maximum unparks after
    // one interval plugged in and two on battery (15 and 60 ms), so a
    // burst that needs cores back never waits on a leftover parking
    // delay, and holds cores awake about 300 ms after a burst on both
    // sources, so the next burst finds them ready. Efficient keeps the
    // Balanced 90 ms unpark spacing and 300 ms park spacing plugged in,
    // and parks sooner on battery (150 ms), where idle cores should
    // stop costing charge sooner. Zero is never used: the documented
    // minimum and real powercfg dumps disagree on it. Where parking is
    // already off (Maximum plugged in keeps every core unparked) these
    // rows are inert; drift treats absent rows as skipped with a reason.
    let park_inc_time = if max { (1, 2) } else { (3, 3) };
    let park_dec_time = if max { (20, 10) } else { (10, 5) };
    // P-core count spacing on hybrid CPUs, in time-check intervals:
    // the minimum spacing before another performance core may come
    // into use, and before one may leave again. Windows ships the
    // unpark spacing at 1 interval in every built-in plan, so the
    // next performance core can return at the very next check, and
    // the park spacing at 3 intervals plain (provisioned systems
    // store 1 to 2), so performance cores can leave again almost at
    // once after a burst. Maximum keeps the Windows 1-interval
    // unpark spacing on both sources, so parallel work that needs
    // another performance core never waits on a leftover delay, and
    // holds performance cores about 300 ms after demand drops,
    // matching the general parking hold above, so the next burst
    // finds them ready instead of paying to wake them again.
    // Efficient keeps 1 interval plugged in and waits 2 on battery
    // (60 ms), so a brief spike does not wake another costly
    // performance core, and holds them 300 ms plugged in and
    // 150 ms on battery, where idle performance cores should stop
    // costing charge sooner. Zero is never used: the documented
    // range starts at 1. Inert where heterogeneous parking is not
    // in effect; the class-1 marking skips non-hybrid CPUs with a
    // reason, and drift treats absent rows as skipped.
    let hetero_inc_time = if max { (1, 1) } else { (1, 2) };
    let hetero_dec_time = if max { (20, 10) } else { (10, 5) };
    // Core parking responsiveness, the trigger and step size beside the
    // parking times above. The overutilization threshold is the busy
    // percent a parked core must reach before Windows considers it
    // overutilized and wants more cores unparked: Windows defaults are
    // 60 High performance, 85 Balanced and 90 Power saver. Maximum uses
    // 60 plugged in (inert there, parking is already off) and 75 on
    // battery, so a busy burst calls cores back before it saturates.
    // Efficient keeps the Balanced 85 on both sources, and the Power
    // saver 90 is never used, so returning work is never left waiting
    // on a nearly saturated core. The increase/decrease policies say
    // how many cores move at once: 0 Ideal (as many as needed), 1
    // Single, 2 All possible, 3 One eighth. Maximum unparks Ideal on
    // both sources and parks Single, so cores return together for a
    // burst but leave one at a time. Efficient unparks Ideal plugged
    // in and One eighth on battery, so a brief spike wakes a share
    // that scales with the machine instead of every core, and parks
    // Ideal, so idle cores stop costing charge promptly. All possible
    // is never used in either direction: waking or parking every core
    // at once is heat one way and stutter the other. Drift treats
    // absent rows as skipped with a reason.
    let park_overutil = if max { (60, 75) } else { (85, 85) };
    let park_inc_pol = if max { (0, 0) } else { (0, 3) };
    let park_dec_pol = if max { (1, 1) } else { (0, 0) };
    // Initial performance for a performance core woken from parking, in
    // percent: the state it starts in before the normal ramp takes over.
    // The plain Windows default is 50 in every built-in plan, so a woken
    // performance core starts at half speed and a burst that needed it
    // back waits through the ramp; provisioned hybrid systems and the
    // maximum-performance overlay use 100. Maximum uses 100 on both
    // sources, so a core called back for a burst answers at full speed
    // at once. Efficient uses 100 plugged in, where short bursts prefer
    // performance cores and a wake is exactly that burst, and keeps the
    // Windows 50 on battery, where short bursts prefer efficient cores
    // and a performance-core wake means real load that can ramp the
    // short distance while saving the start-up heat. This is a starting
    // state only: boost, preference and thresholds still govern how
    // long it stays there. Marked class-1, so non-hybrid CPUs skip it.
    let pcore_initial_perf = if max { (100, 100) } else { (100, 50) };
    // Latency sensitivity hint performance, in percent: Windows raises
    // processor performance system-wide to this level when an event
    // before a latency-sensitive operation is detected, such as a
    // mouse button release, a touch gesture starting or stopping, or
    // Enter going down. Zero ignores those hints entirely, which is
    // the Power Saver value for the base row and makes clicks and key
    // presses wait on the normal ramp. Balanced and High performance
    // use 99 for the base row; the performance-core copy ships at a
    // plain 50 and is provisioned to 99 on hybrid systems. Maximum
    // uses 99 on both sources for both core classes, so input is
    // answered at once. Efficient uses 99 plugged in, and on battery
    // 75 for efficient cores and the plain 50 for performance cores:
    // short bursts prefer efficient cores there, so the hint still
    // lifts the cores doing the work without spiking every core to
    // full on each click. The raise is brief and ends with the hint;
    // boost, preference and thresholds still govern sustained load.
    // The class-2 copy Windows 11 exposes ships at the plain 50 in
    // every built-in plan; it follows the performance-core values,
    // so the third core class answers a hint the same way instead
    // of staying at half speed while the other classes lift.
    let latency_hint_e = if max { (99, 99) } else { (99, 75) };
    let latency_hint_p = if max { (99, 99) } else { (99, 50) };
    // Processor idle time check, in microseconds: the time that must
    // elapse since the last idle-state promotion or demotion before
    // idle states may be promoted or demoted again, so it spaces the
    // decisions the promote/demote thresholds above ask for. Every
    // built-in Windows plan ships 50000 (50 ms) on both sources, and
    // the value may run to 200000, so a leftover tweak can leave a
    // core stuck in a deep idle state for 200 ms after work returns,
    // or stuck shallow long after it left. Maximum plugged in uses
    // 30000, the value Microsoft's mobile battery guide recommended
    // and one scheduling quantum, so a returning burst demotes the
    // core to a lighter state sooner and the shallow-idle thresholds
    // above act at their intended pace. On battery, and in Efficient
    // on both sources, the Windows 50000 stands: the slower spacing
    // avoids bouncing between idle states where each wake costs
    // charge. Nothing below 30000 is used, so the check never churns
    // faster than the scheduler quantum it follows.
    let idle_time_check = if max { (30000, 50000) } else { (50000, 50000) };
    // Idle threshold scaling: 0 disable, 1 enable. When enabled, the
    // promote/demote thresholds above are scaled by the current
    // performance state, so at lower speeds a core reaches deeper
    // idle sooner. Balanced and High performance ship it disabled;
    // Power Saver enables it on both sources. Maximum disables it
    // on both sources, so the shallow-idle thresholds it sets apply
    // exactly and are never rescaled under returning work.
    // Efficient disables it plugged in, keeping thresholds exact
    // and predictable at a desk, and enables it on battery, where
    // speeds run lower and scaling lets idle cores sink deeper
    // sooner, the one place the Power Saver behaviour pays.
    let idle_scaling = if max { (0, 0) } else { (0, 1) };
    // Latency hint energy performance preference, in percent: the EPP
    // the processor leans to while a latency hint above is active, on
    // autonomous systems. Zero favors performance, 100 favors energy
    // savings. Every built-in Windows plan ships 100 on both sources
    // for both core classes, so the hint raises the performance level
    // while the preference still leans fully to saving and fights it.
    // Maximum leans fully to performance for the brief hint on both
    // sources and both classes. Efficient leans one step toward
    // performance from its steady EPP (50 to 25 plugged in, 75 to 50
    // on battery for efficient cores), so input still answers fast
    // without a full spike on each click; performance cores on
    // battery keep the steady 75, where short bursts prefer efficient
    // cores and a hint should not spike the costly cores. The hint
    // value never leans more to saving than the steady EPP, and 100
    // is never used. The class-2 copy follows the performance-core
    // values, so no core class keeps the full-saving lean that
    // fights the hint. Absent on Windows 10 and on systems without
    // autonomous performance states; drift treats an absent base row
    // as skipped with a reason, never permanent drift.
    let latency_hint_epp_e = if max { (0, 0) } else { (25, 50) };
    let latency_hint_epp_p = if max { (0, 0) } else { (25, 75) };
    // Latency hint minimum unparked cores, in percent: while a
    // latency hint above is active, at least this share of cores
    // (and of performance cores, through the class-1 copy) stays
    // unparked, so the work the hint precedes finds cores already
    // awake instead of waiting for the parking engine to call them
    // back. The base row ships at 50 in every built-in Windows
    // plan; the performance-core copy ships at a plain 0 and is
    // provisioned to 50 on hybrid systems. Maximum plugged in
    // keeps every core unparked for the brief hint, matching its
    // parking minimum there. On battery, and in Efficient on both
    // sources, the Windows 50 stands for both classes: half the
    // cores awake answers input and parallel interface work at
    // once, while the rest may stay parked where each wake costs
    // charge. Zero is never used, so a leftover tweak can never
    // leave a hint waking no performance cores at all. Drift
    // treats an absent base row as skipped with a reason, never
    // permanent drift; the class-1 copy is marked, so non-hybrid
    // CPUs skip it with a reason.
    let latency_hint_unpark = if max { (100, 50) } else { (50, 50) };
    // Processor duty cycling: caps performance by forcing the
    // processor idle for slices of time, a coarse throttle below the
    // normal performance states. Every built-in Windows plan ships
    // it disabled on both sources, Power Saver included, because
    // proper performance and idle states already scale smoothly
    // where duty cycling only stutters. Both modes keep it disabled
    // on both sources as a guardrail, so a leftover tweak that
    // enabled it can never cap a burst or chop input response;
    // Efficient saves through the preference, parking and idle
    // states above instead. Absent on systems without the
    // capability; drift treats an absent row as skipped with a
    // reason, never permanent drift.
    let duty_cycling = (0, 0);
    // Processor idle state maximum: the deepest idle state type
    // that should be used, 0 to 20. Zero means the setting is
    // ignored and there is no restriction on how deep idle goes;
    // a small leftover value, such as 1 from a latency tweak,
    // caps cores at a shallow idle state, so an idle machine
    // keeps burning power and heat it never needed to. Both
    // modes set zero on both sources as a guardrail, clearing
    // any such cap: how deep an idle core actually sinks is
    // still governed by the promote/demote thresholds, time
    // check and scaling above, so Maximum plugged in still
    // wakes fast and Efficient still saves. Absent on some
    // systems; drift treats an absent row as skipped with a
    // reason, never permanent drift.
    let idle_state_max = (0, 0);
    // Allow throttle states: 0 Off, 1 On, 2 Automatic (use ACPI
    // throttle states, T-states, only when they are power efficient).
    // Every built-in Windows plan ships Automatic on both sources.
    // T-states throttle by inserting stop-clock cycles below the
    // normal performance states, a coarse legacy mechanism modern
    // processors largely supersede with performance and idle states.
    // Maximum plugged in turns them Off, so clock-gating throttling
    // can never cap or chop work while power is free; idle states
    // above still let heat leave between bursts. On battery, and in
    // Efficient on both sources, Automatic stands as Windows ships
    // it, so the saving is taken only where Windows judges it power
    // efficient. On is never used: forcing throttle states can lock
    // the processor into a throttled state the performance settings
    // did not ask for. Absent on systems without the capability;
    // drift treats an absent row as skipped with a reason.
    let throttle_states = if max { (0, 2) } else { (2, 2) };
    // Core parking concurrency headroom threshold, in percent: an
    // extra core unparks when even the least busy awake core is
    // above this value, which is how Windows detects that work has
    // become parallel and one more core would help. The plain
    // Windows default is 20 in every built-in plan; hybrid systems
    // are provisioned higher (50 plugged in, 60 on battery in
    // Balanced, 80/70 in Power Saver). Maximum plugged in keeps
    // the plain 20, so parallel work gets another core early
    // instead of queueing behind a leftover threshold near 100,
    // which would forbid unparking almost entirely. On battery
    // Maximum uses 50, the provisioned High performance value, so
    // a brief parallel blip does not wake a core for nothing.
    // Efficient mirrors the provisioned Balanced pair (50, 60):
    // the awake set must be genuinely busy before another core
    // wakes and starts costing charge. The 80 Power Saver point
    // is never used, so returning parallel work never waits on a
    // nearly saturated set. Absent on systems without the
    // capability; drift treats an absent row as skipped with a
    // reason, never permanent drift.
    let park_headroom = if max { (20, 50) } else { (50, 60) };
    // Core parking concurrency threshold, in percent: the ideal
    // unparked count is the smallest number of processors that
    // would have handled more than this share of recent activity,
    // so a higher threshold keeps more processors unparked and a
    // lower one parks more aggressively. A real powercfg dump
    // shows 50 on battery. Maximum uses 90 plugged in and 75 on
    // battery, so bursts that regularly need many cores keep
    // those cores in the awake set instead of paying to wake
    // them again. Efficient uses 75 plugged in and keeps the
    // observed Windows 50 on battery, so idle cores park where
    // the saving pays. 100 is never used, so a truly idle
    // machine can still park down, and a near-zero leftover
    // that would park cores under regular parallel work is
    // capped. Absent on systems without the capability; drift
    // treats an absent row as skipped with a reason.
    let park_concurrency = if max { (90, 75) } else { (75, 50) };
    // Core parking distribution threshold, in percent: the
    // utilization Windows assumes per core when it works out how
    // many cores the current load would need if spread evenly,
    // which selects how many processors utility is distributed
    // to (never more than the unparked set) and affects
    // performance selection. Lower values keep more cores
    // unparked, because the same load spread at a lower assumed
    // utilization needs more cores to carry it. Maximum uses 50
    // plugged in and 75 on battery, so parallel work is spread
    // over a wider awake set instead of concentrating on a few
    // cores while the rest stay parked and returning threads
    // wait to wake them. Efficient uses 75 plugged in and 90 on
    // battery, so the same load is carried by fewer cores and
    // the rest may park and stop costing charge. Zero and 100
    // are never used: zero would spread even light load over
    // every core, and 100 concentrates load as far as the
    // setting allows. Microsoft documents the row as not
    // applicable on autonomous systems, where the hardware path
    // governs; drift treats an absent row as skipped with a
    // reason, never permanent drift. No shipped default is
    // claimed; the values follow the documented direction and
    // stay bounded between 50 and 90.
    let park_distribution = if max { (50, 75) } else { (75, 90) };
    // Parked performance state: the target frequency a core
    // holds while parked. 0 No Preference (Windows decides,
    // the shipped default in every built-in plan), 1 Deepest
    // (minimum target frequency, most saving), 2 Lightest
    // (maximum target frequency, quickest to resume work).
    // Maximum plugged in uses Lightest, so a core that does
    // park is already at full target frequency when parallel
    // work calls it back instead of ramping from the floor;
    // on battery it keeps the Windows No Preference, so a
    // parked core never holds a high target frequency where
    // each wake costs charge. Efficient keeps No Preference
    // plugged in and uses Deepest on battery, so parked
    // cores sit at the minimum target frequency where the
    // saving pays most. Lightest is never used on battery
    // and Deepest is never used plugged in, so neither mode
    // pays the wrong side of the trade. The class-1 copy is
    // marked, so non-hybrid CPUs skip it with a reason;
    // drift treats an absent base row as skipped with a
    // reason, never permanent drift.
    let parked_perf = if max { (2, 0) } else { (0, 1) };
    // SMT unpark policy: which logical processors are unparked
    // first when work returns. 0 Core (unpark all logical
    // processors in a core as a group, the shipped default in
    // every built-in plan), 1 Core per Thread (one core per
    // each thread), 2 Round robin (among cores), 3 Sequential
    // (one by one from a core). SMT sibling threads share one
    // physical core's execution resources, so filling siblings
    // first makes parallel threads queue on each other while
    // whole cores stay parked. Maximum uses Core per Thread
    // on both sources, so each returning thread gets its own
    // physical core first and only then siblings. Efficient
    // keeps the Windows Core group value on both sources, so
    // fewer physical cores wake where each wake costs charge.
    // Sequential is never used: it packs siblings first, the
    // worst per-thread latency. Inert on CPUs without SMT;
    // absent on Windows 10, so drift treats an absent row as
    // skipped with a reason, never permanent drift.
    let smt_unpark = if max { (1, 1) } else { (0, 0) };
    // Cache-aware unpark policies: a module is the logical
    // processors sharing one L2 cache, a complex those sharing
    // one last-level cache. 0 no preference (the plain Windows
    // default in every built-in plan), 1 round robin among
    // modules/complexes, 2 sequential, one module/complex at a
    // time. Provisioned hybrid systems store module round robin
    // plugged in and sequential on battery in Balanced, and
    // round robin on both sources in High performance. Maximum
    // mirrors that High performance pair for both rows, so
    // returning parallel threads spread over separate cache
    // domains first, each with its own cache and bandwidth,
    // instead of packing into one shared cache while other
    // domains stay parked. Efficient mirrors the provisioned
    // Balanced module pair and applies the same shape to the
    // complex row: round robin plugged in, sequential on
    // battery, so returning work fills one cache domain before
    // waking the next and the rest may stay parked where each
    // wake costs charge. Inert where cores share one cache
    // domain; absent on Windows 10, so drift treats absent
    // rows as skipped with a reason, never permanent drift.
    let cache_unpark = if max { (1, 1) } else { (1, 2) };
    // Interrupt steering: which processors device interrupts are
    // routed to. 0 Default, 1 Any processor, 2 Any unparked
    // processor with time delay, 3 Any unparked processor,
    // 4 Lock interrupt routing, 5 Processor 0, 6 Processor 1.
    // A leftover pin to one processor piles every device
    // interrupt onto a single core while the rest sit idle, a
    // classic source of stutter under storage, network and GPU
    // load. Maximum plugged in routes to any processor, so
    // interrupt work spreads over the whole machine where power
    // is free; on battery it routes to any unparked processor,
    // so an interrupt never wakes a parked core just to service
    // it. Efficient routes to any unparked processor plugged
    // in, and on battery adds the time delay, so a brief
    // interrupt burst is absorbed by the awake cores before
    // more are called back where each wake costs charge.
    // Locking the routing and pinning to processor 0 or 1 are
    // never used, and Default is never left in place. Applies
    // on desktops too; drift treats an absent row as skipped
    // with a reason, never permanent drift.
    let interrupt_steering = if max { (1, 3) } else { (3, 2) };
    // Utility distribution: whether the parking engine spreads
    // movable load evenly across the unparked processors when it
    // predicts how much work each one will carry and how many
    // cores are needed. 0 Disabled, 1 Enabled. Microsoft
    // documents it as a power-efficiency optimization that can
    // lower requested frequencies for reasonably steady work,
    // enabled by default in Balanced for some processors, and
    // recommends disabling it for workloads with high activity
    // bursts or work that quickly and randomly shifts across
    // processors, where the even-spread prediction under-reads
    // the burst. Maximum plugged in disables it, so bursty
    // work is judged on its real per-core load; on battery it
    // stays enabled, so steady work still lowers requested
    // frequencies where each wake costs charge. Efficient
    // enables it on both sources, where steady-state saving
    // is the point. The parking distribution threshold above
    // only applies while this is enabled, so Maximum plugged
    // in deliberately leaves that row inert. Applies on
    // desktops too; drift treats an absent row as skipped
    // with a reason, never permanent drift.
    let utility_distribution = if max { (0, 1) } else { (1, 1) };
    // WPS minimum efficiency score: the minimum efficiency
    // score for a core to be considered efficient/small for
    // WPS, 0-255, and a value of 0 disables the policy.
    // Windows ships 0 in every built-in plan on both sources,
    // so which cores count as efficient is decided by the
    // hardware classes and the scheduling policies above, not
    // by a score threshold. A leftover nonzero threshold from
    // a tweak pack reclassifies cores by that score instead,
    // which can quietly fight the scheduling and parking
    // policies this table sets. Both modes keep the Windows
    // value, policy disabled, on both sources. New since
    // Windows 10 21H2 and absent on Windows 10, so drift
    // treats an absent row as skipped with a reason, never
    // permanent drift. Applies on desktops too.
    let wps_efficiency_score = (0, 0);
    // E-core floor when P-cores wake: the performance-state
    // floor for class-0 (efficient) cores while class-1
    // (performance) cores are unparked, 0-100%. Windows ships
    // a plain default of 100 in every built-in plan on both
    // sources, so the moment a performance core wakes, every
    // efficient core is also held at full performance state,
    // even for light background work; provisioned systems
    // store 0 instead, no floor at all. Maximum plugged in
    // keeps the Windows 100, so background threads on
    // efficient cores never lag behind the performance cores
    // carrying the main work while power is free; on battery
    // it halves to 50, still responsive without holding every
    // efficient core at full state where each wake costs
    // charge. Efficient uses 50 plugged in and 0 on battery,
    // the provisioned no-floor value, so efficient cores
    // follow their own load and the energy preference instead
    // of being dragged to full state by a waking performance
    // core. Inert on single-class CPUs; drift treats an
    // absent row as skipped with a reason, never permanent
    // drift. Applies on desktops too.
    let ecore_floor_when_p_wakes = if max { (100, 50) } else { (50, 0) };
    // Hetero containment policy: enables or disables the
    // containment policy for heterogeneous processor parking,
    // the Windows mechanism that keeps parking decisions for
    // mixed core classes inside their containment zones
    // instead of treating every core as interchangeable.
    // Windows ships it enabled (1) in every built-in plan on
    // both sources. A leftover disabled value from a tweak
    // pack turns that containment off, so parking can call
    // back or park the wrong class against the scheduling,
    // unpark and floor policies this table sets. Both modes
    // keep the Windows value, enabled, on both sources; the
    // modes differ through those policies, not by switching
    // containment off. New since Windows 10 21H2 and absent
    // on Windows 10, so drift treats an absent row as
    // skipped with a reason, never permanent drift. Inert on
    // single-class CPUs. Applies on desktops too.
    let hetero_containment = (1, 1);
    // Containment escape thresholds: the important-utility
    // percentage that, once met, lets workload move out of
    // the efficiency containment zone to the hybrid zone,
    // and out of the hybrid zone to no containment. Windows
    // ships both at 0 in every built-in plan on both
    // sources, so containment never holds workload back
    // behind a utility bar of its own. A leftover raised
    // threshold from a tweak pack can pin busy work inside
    // the efficiency zone, away from the fast cores the
    // scheduling policy chose, or pin it in the hybrid zone
    // against the unpark policies. Both modes restore the
    // Windows 0 on both sources; the modes differ through
    // the scheduling, parking and preference policies, not
    // by trapping workload in a zone. New since Windows 10
    // 21H2 and absent on Windows 10, so drift treats absent
    // rows as skipped with a reason, never permanent drift.
    // Inert on single-class CPUs. Applies on desktops too.
    let containment_escape = (0, 0);
    // Containment busy thresholds: the busy percentage that
    // must be met when Windows calculates the containment
    // cross from the efficiency zone to the hybrid zone, and
    // from the hybrid zone to no containment. Windows ships
    // both at 0 in every built-in plan on both sources, so
    // crossing out of a zone never waits on a busy bar of its
    // own, on top of the utility escape bars above. A
    // leftover raised threshold from a tweak pack can hold
    // workload in the efficiency or hybrid zone until the
    // cores are far busier than the scheduling policy needs,
    // pinning busy work away from the fast cores it chose.
    // Both modes restore the Windows 0 on both sources; the
    // modes differ through the scheduling, parking and
    // preference policies, not by gating a zone cross. New
    // since Windows 10 21H2 and absent on Windows 10, so
    // drift treats absent rows as skipped with a reason,
    // never permanent drift. Inert on single-class CPUs.
    // Applies on desktops too.
    let containment_busy = (0, 0);
    // Thread architecture class limits: the lower and upper
    // processor architecture class a long-running or
    // short-running thread may run on. Windows ships the
    // full range in every built-in plan on both sources,
    // lower 0 and upper 255, so no core class is excluded
    // by a hard limit; the scheduling policies above only
    // prefer a class, and every core stays available when
    // real load arrives. A leftover narrowed range from a
    // tweak pack can bar long work from the fast cores or
    // short bursts from the efficient cores outright,
    // against those preferences, in either mode. Both
    // modes restore the full Windows range on both
    // sources for both thread kinds. New since Windows 10
    // 21H2 and absent on Windows 10, so drift treats
    // absent rows as skipped with a reason, never
    // permanent drift. Inert on single-class CPUs.
    // Applies on desktops too.
    let thread_arch_lower = (0, 0);
    let thread_arch_upper = (255, 255);
    // Processor restriction count: the restriction
    // processor count for a thread QoS class. Windows
    // ships 0 in every built-in plan on both sources, so
    // no restriction count is in force; the scheduling
    // and parking policies above decide which cores work
    // runs on. A leftover nonzero count from a tweak
    // pack can restrict that thread class against those
    // policies in either mode. Both modes restore the
    // Windows 0 on both sources. New since Windows 10
    // 21H2 and absent on Windows 10, so drift treats an
    // absent row as skipped with a reason, never
    // permanent drift. Applies on desktops too.
    let restriction_count = (0, 0);
    // Processor resource priority, one copy per core class:
    // Windows ships 100 percent in every built-in plan on
    // both sources for all three copies, so no core class
    // carries a lowered resource priority. A leftover
    // lowered value from a tweak pack can deprioritise a
    // whole core class against the scheduling, parking
    // and preference policies above in either mode. Both
    // modes restore the Windows 100 on both sources for
    // every class. New since Windows 10 21H2 and absent
    // on Windows 10, so drift treats absent rows as
    // skipped with a reason, never permanent drift. The
    // class-1 copy is marked, so non-hybrid CPUs skip it
    // with a reason; the class-2 copy follows the other
    // class-2 rows. Applies on desktops too.
    let resource_priority = (100, 100);
    // Device idle policy: chooses whether devices integrated with the
    // kernel power manager's idle detection use their performance idle
    // timeouts (0) or their conservation idle timeouts (1) while the
    // system is running. It invents no timeout of its own and never
    // disables device idle; it only picks which driver-provided set
    // applies. Windows defaults: High performance 0/0, Balanced 0 AC /
    // 1 DC, Power saver 1/1. Maximum mirrors High performance on both
    // sources, so a device is never powered down early under work
    // that is about to return to it. Efficient mirrors Balanced:
    // performance timeouts plugged in, where the saving is worth
    // nothing, and conservation timeouts on battery, where an idle
    // device should stop costing charge sooner. The Power saver
    // plugged-in value is never used. Drift treats an absent row as
    // skipped with a reason, never permanent drift.
    let device_idle = if max { (0, 0) } else { (0, 1) };
    // Integrated graphics power plan, where the driver exposes
    // one in the plan (Intel integrated graphics): 0 maximum
    // battery life, 1 balanced, 2 maximum performance. It only
    // governs the integrated GPU; per-app GPU preference still
    // decides which GPU an app runs on, and a discrete GPU is
    // untouched. Maximum plugged in uses maximum performance,
    // so the desktop, video and light 3D on the integrated GPU
    // never sit in a leftover battery-life state while power is
    // free, and balanced on battery, where the integrated GPU
    // is usually the display GPU and maximum battery life can
    // stutter the interface. Efficient uses balanced plugged
    // in, the value systems ship with, and maximum battery
    // life on battery, where the integrated GPU is a steady
    // drain and the saving pays. Machines without the row
    // (other integrated graphics, discrete-only desktops)
    // skip it: drift treats an absent row as skipped with a
    // reason, never permanent drift. Applies on desktops too.
    let igpu_plan = if max { (2, 1) } else { (1, 0) };
    let s = |name, subgroup, setting, v: (u32, u32), class1, why| PowerSetting {
        name,
        subgroup,
        setting,
        ac: v.0,
        dc: v.1,
        class1,
        class2: false,
        portable_only: false,
        why,
    };
    // Class-2 copy of a processor row: same value as the other core
    // classes, marked so a system without the row (Windows 10) skips
    // it with a reason instead of failing or drifting forever.
    let c2 = |name, subgroup, setting, v: (u32, u32), why| PowerSetting {
        name,
        subgroup,
        setting,
        ac: v.0,
        dc: v.1,
        class1: false,
        class2: true,
        portable_only: false,
        why,
    };
    let p = |name, subgroup, setting, v: (u32, u32), class1, why| PowerSetting {
        name,
        subgroup,
        setting,
        ac: v.0,
        dc: v.1,
        class1,
        class2: false,
        portable_only: true,
        why,
    };
    vec![
        s("CPU min E-cores %", SUB_PROCESSOR, "893dee8e-2bef-41e0-89c6-b55d0929964c", (5, 5), false, "Why: idle floor stays low in both modes; a high floor is heat, not speed"),
        s("CPU min P-cores %", SUB_PROCESSOR, "893dee8e-2bef-41e0-89c6-b55d0929964d", (5, 5), true, "Why: idle floor stays low in both modes; a high floor is heat, not speed"),
        c2("CPU min class-2 cores %", SUB_PROCESSOR, "893dee8e-2bef-41e0-89c6-b55d0929964e", (5, 5), "Why: Windows 11 exposes a third processor efficiency class, and its idle floor stays low in both modes like the other classes; a high floor is heat, not speed, and no core class is left on a leftover floor"),
        s("CPU max E-cores %", SUB_PROCESSOR, "bc5038f7-23e0-4960-96da-33abaf5935ec", cpu_max, false, "Why: ceiling stays 100; boost mode is the single heat lever, not a stacked cap"),
        s("CPU max P-cores %", SUB_PROCESSOR, "bc5038f7-23e0-4960-96da-33abaf5935ed", cpu_max, true, "Why: ceiling stays 100; boost mode is the single heat lever, not a stacked cap"),
        c2("CPU max class-2 cores %", SUB_PROCESSOR, "bc5038f7-23e0-4960-96da-33abaf5935ee", cpu_max, "Why: the third efficiency class ceiling stays 100 like the other classes; boost mode is the single heat lever, not a stacked cap, and no core class is left capped by a leftover value"),
        s("Boost mode", SUB_PROCESSOR, "be337238-0d82-4146-a960-4f3749d470c7", boost, false, "Why: Maximum aggressive plugged in, enabled on battery; Efficient enabled on AC, off on battery where boost heat costs most"),
        s("EPP E-cores", SUB_PROCESSOR, "36687f9e-e3a5-4dbf-b1dc-15eb381c6863", epp, false, "Why: performance bias only where power is free; never pinned to 100, responsiveness kept"),
        s("EPP P-cores", SUB_PROCESSOR, "36687f9e-e3a5-4dbf-b1dc-15eb381c6864", epp, true, "Why: performance bias only where power is free; never pinned to 100, responsiveness kept"),
        c2("EPP class-2 cores", SUB_PROCESSOR, "36687f9e-e3a5-4dbf-b1dc-15eb381c6865", epp, "Why: the third efficiency class follows the same energy preference as the other classes, performance bias only where power is free and never pinned to 100, so no core class keeps a leftover preference that fights the mode"),
        s("Parking min E-cores %", SUB_PROCESSOR, "0cc5b647-c1df-4637-891a-dec35c318583", park_e, false, "Why: no parking plugged in for latency; idle cores may park on battery or in Efficient"),
        s("Parking min P-cores %", SUB_PROCESSOR, "0cc5b647-c1df-4637-891a-dec35c318584", park_p, true, "Why: P-cores awake plugged in; park first when saving, they cost the most power"),
        s("Hetero parking policy", SUB_PROCESSOR, "7f2f5cfa-f10c-4823-b5e1-e93ae85f46b5", hetero, false, "Why: hybrid CPUs only matter here; Efficient parks by core class, Maximum does not"),
        s("Soft park latency us", SUB_PROCESSOR, "97cfac41-2217-47eb-992d-618b1977c907", soft_park_latency, false, "Why: Maximum disables soft parking on both sources, as Windows ships it in every plan, so a parked core is never handed work until it is properly unparked and a leftover large latency value can never put latency-sensitive work on a parked core; Efficient allows a soft-parked core to be used for work that can tolerate 1000 microseconds, the provisioned Windows value, so latency-tolerant work does not pay to unpark another core where each wake costs charge, and a value above that provisioned point is never used"),
        s("Scheduling policy", SUB_PROCESSOR, "93b8b6dc-0698-4d1c-9ee4-0644e900c85d", sched, false, "Why: long-running work goes to fast cores for Maximum, efficient cores for Efficient"),
        s("Short thread scheduling", SUB_PROCESSOR, "bae08b81-2d5e-4688-ad6a-13243356654b", short_sched, false, "Why: short latency-sensitive bursts prefer fast cores in Maximum and plugged-in Efficient, so input and UI stay snappy while long work saves; Efficient on battery prefers efficient cores, so a brief burst does not wake a parked performance core, and no core class is ever excluded"),
        s("Cooling policy", SUB_PROCESSOR, "94d3a615-a899-4ac5-ae2b-e4d8f634367f", cool, false, "Why: Maximum cools actively before slowing; Efficient slows first, fans stay quiet, curve always automatic"),
        s("Boost policy %", SUB_PROCESSOR, "45bcc044-d885-43e2-8605-ee0ec6e96b59", boost_pol, false, "Why: boost bias matches the power source, full only plugged in"),
        s("Idle disable", SUB_PROCESSOR, "5d76a2ca-e8c0-402f-a133-2158492d58ad", (0, 0), false, "Why: guardrail, CPU idle states always allowed so heat can leave"),
        s("Idle state maximum", SUB_PROCESSOR, "9943e905-9a30-4ec1-9b99-44dd3b76f7a2", idle_state_max, false, "Why: guardrail, zero means no cap on how deep an idle core may sink in either mode on either source, so a leftover latency tweak that capped cores at a shallow idle state can never leave an idle machine burning power and heat; the idle thresholds above still decide how deep a core actually goes, so Maximum plugged in still wakes fast"),
        s("Idle promote threshold %", SUB_PROCESSOR, "7b224883-b3cc-4d79-819f-8374152cbe7c", idle_promote, false, "Why: Maximum plugged in keeps the shallow-idle threshold, so a briefly idle core does not sink into a deep idle state and pay wake latency on the next burst; battery and Efficient let idle cores sink deeper where the saving pays, and the deepest-saving threshold is never used"),
        s("Idle demote threshold %", SUB_PROCESSOR, "4b92d758-5a24-4851-a470-815d78aee119", idle_demote, false, "Why: Maximum plugged in returns a core to a lighter idle state early, so returning work wakes fast; battery and Efficient stay deeper longer where the saving pays, and the gap below the promote threshold stops a core bouncing between idle states"),
        s("Idle time check us", SUB_PROCESSOR, "c4581c31-89ab-4597-8e2b-9c9cab440e6b", idle_time_check, false, "Why: Maximum plugged in re-checks idle states after 30 ms instead of the Windows 50 ms, so a returning burst demotes a core to a lighter idle state sooner and never waits on a leftover 200 ms spacing; battery and Efficient keep the Windows spacing, so cores do not bounce between idle states where each wake costs charge"),
        s("Idle threshold scaling", SUB_PROCESSOR, "6c2993b0-8f48-481f-bcc6-00dd2742aa06", idle_scaling, false, "Why: Maximum and plugged-in Efficient keep idle thresholds exact as set, never rescaled by the current speed, so returning work wakes from the intended shallow idle; Efficient on battery enables scaling, as Windows Power Saver does, so at lower speeds idle cores sink deeper sooner where the saving pays"),
        s("CPU autonomous mode", SUB_PROCESSOR, "8baa4a8a-14c6-4451-8e8b-14bdbd197537", autonomous_mode, false, "Why: guardrail, the processor picks its own performance state through the fast hardware path in both modes on both sources, so the energy performance preference values above actually take effect instead of being silently ignored after a previous tweak"),
        s("Autonomous window us", SUB_PROCESSOR, "cfeda3d0-7697-4566-a922-a9086cd49dfa", autonomous_window, false, "Why: Maximum plugged in averages load over a short 10 ms window, so a real burst is answered at once and a leftover window of seconds can never leave the processor reacting late; battery and Efficient use 30 ms, and Efficient on battery 60 ms, so brief spikes do not buy heat where the saving pays, and zero is never used"),
        s("Perf increase E-cores %", SUB_PROCESSOR, "06cadf0e-64ed-448a-8927-ce7bf90eb35d", perf_inc, false, "Why: where the OS picks the performance state instead of the hardware, Maximum plugged in ramps up at 30% busy so real load is answered early, while battery and Efficient wait for heavier load before buying heat; on autonomous systems this row is inert and the hardware path governs"),
        s("Perf increase P-cores %", SUB_PROCESSOR, "06cadf0e-64ed-448a-8927-ce7bf90eb35e", perf_inc, true, "Why: where the OS picks the performance state instead of the hardware, Maximum plugged in ramps up at 30% busy so real load is answered early, while battery and Efficient wait for heavier load before buying heat; on autonomous systems this row is inert and the hardware path governs"),
        s("Perf decrease E-cores %", SUB_PROCESSOR, "12a0ab44-fe28-4fa9-b3bd-4b64f44960a6", perf_dec, false, "Why: Maximum plugged in holds its performance state until the core is nearly idle at 10% busy, while battery and Efficient step down sooner where the saving pays; the gap below the increase threshold is hysteresis, so the state never oscillates around one load level"),
        s("Perf decrease P-cores %", SUB_PROCESSOR, "12a0ab44-fe28-4fa9-b3bd-4b64f44960a7", perf_dec, true, "Why: Maximum plugged in holds its performance state until the core is nearly idle at 10% busy, while battery and Efficient step down sooner where the saving pays; the gap below the increase threshold is hysteresis, so the state never oscillates around one load level"),
        s("Perf increase policy E-cores", SUB_PROCESSOR, "465e1f50-b610-473a-ab58-00d1077dc418", perf_inc_pol, false, "Why: where the OS picks the performance state, Maximum plugged in ramps to the ideal state biased toward responsiveness, so bursts are answered fast without pinning the highest state on every ramp; Efficient on battery steps up one state at a time, so a brief burst does not buy a jump in heat"),
        s("Perf increase policy P-cores", SUB_PROCESSOR, "465e1f50-b610-473a-ab58-00d1077dc419", perf_inc_pol, true, "Why: where the OS picks the performance state, Maximum plugged in ramps to the ideal state biased toward responsiveness, so bursts are answered fast without pinning the highest state on every ramp; Efficient on battery steps up one state at a time, so a brief burst does not buy a jump in heat"),
        s("Perf decrease policy E-cores", SUB_PROCESSOR, "40fbefc7-2e9d-4d25-a185-0cfd8574bac6", perf_dec_pol, false, "Why: Maximum plugged in steps down one state at a time, so clocks do not drop away under work that is about to return; everywhere else the state returns straight to ideal, and the lowest-state Rocket drop is never used, so a returning burst never starts from the floor"),
        s("Perf decrease policy P-cores", SUB_PROCESSOR, "40fbefc7-2e9d-4d25-a185-0cfd8574bac7", perf_dec_pol, true, "Why: Maximum plugged in steps down one state at a time, so clocks do not drop away under work that is about to return; everywhere else the state returns straight to ideal, and the lowest-state Rocket drop is never used, so a returning burst never starts from the floor"),
        s("Perf check interval ms", SUB_PROCESSOR, "4d2b0152-7d5c-498b-88e2-34345392a2c5", perf_check, false, "Why: guardrail, Windows re-checks the processor speed and core parking every 15 ms for Maximum plugged in and 30 ms otherwise, so a leftover latency tweak cannot leave ramping and unparking waiting seconds between decisions; the check itself is cheap, and slower is sluggish, not saving"),
        s("Perf increase time E-cores", SUB_PROCESSOR, "984cf492-3bed-4488-a8f9-4286c97bf5aa", perf_inc_time, false, "Why: where the OS picks the performance state, increases are spaced one check interval apart in Maximum and two for Efficient on battery, so a real burst ramps within 60 ms instead of the 600 ms Power Saver spacing, while brief spikes on battery buy less heat"),
        s("Perf increase time P-cores", SUB_PROCESSOR, "984cf492-3bed-4488-a8f9-4286c97bf5ab", perf_inc_time, true, "Why: where the OS picks the performance state, increases are spaced one check interval apart in Maximum and two for Efficient on battery, so a real burst ramps within 60 ms instead of the 600 ms Power Saver spacing, while brief spikes on battery buy less heat"),
        s("Perf decrease time E-cores", SUB_PROCESSOR, "d8edeb9b-95cf-4f95-a73c-b061973693c8", perf_dec_time, false, "Why: Maximum plugged in waits two check intervals between step-downs, so a brief dip does not drop clocks under work that is about to return; everywhere else one interval, so idle periods still step down promptly where the saving pays"),
        s("Perf decrease time P-cores", SUB_PROCESSOR, "d8edeb9b-95cf-4f95-a73c-b061973693c9", perf_dec_time, true, "Why: Maximum plugged in waits two check intervals between step-downs, so a brief dip does not drop clocks under work that is about to return; everywhere else one interval, so idle periods still step down promptly where the saving pays"),
        s("Perf history E-cores", SUB_PROCESSOR, "7d24baa7-0b84-480f-840c-1b0743c00f5f", perf_history, false, "Why: utility is averaged over this many check intervals before Windows decides to ramp, so Maximum uses the latest interval only on both sources and a burst is seen at the next check instead of being averaged away by a leftover count of seconds; Efficient plugged in does the same, and on battery averages three intervals, 90 ms, so a shorter spike does not buy heat while real load still crosses at once"),
        s("Perf history P-cores", SUB_PROCESSOR, "7d24baa7-0b84-480f-840c-1b0743c00f60", perf_history, true, "Why: on hybrid CPUs performance-core utility is averaged over this many check intervals, so Maximum uses the latest interval only and a burst on the fast cores is seen at the next check; Efficient on battery averages three intervals, 90 ms, so a brief spike does not spike the costly cores, and a leftover count that averages seconds of history is never left in place"),
        s("Freq cap E-cores MHz", SUB_PROCESSOR, "75b0ae3f-bce0-45a7-8c89-c9611c25e100", (0, 0), false, "Why: guardrail, clears any leftover frequency cap from other tools"),
        s("Freq cap P-cores MHz", SUB_PROCESSOR, "75b0ae3f-bce0-45a7-8c89-c9611c25e101", (0, 0), true, "Why: guardrail, clears any leftover frequency cap from other tools"),
        c2("Freq cap class-2 cores MHz", SUB_PROCESSOR, "75b0ae3f-bce0-45a7-8c89-c9611c25e102", (0, 0), "Why: guardrail, clears any leftover frequency cap on the third core class Windows 11 exposes, as Windows ships it at zero in every plan, so no core class stays capped in MHz while the others run free and boost mode stays the single heat lever"),
        s("Parking max E-cores %", SUB_PROCESSOR, "ea062031-0e34-4ff1-9b6d-eb1059334028", (100, 100), false, "Why: guardrail, every core can wake when real load arrives"),
        s("Parking max P-cores %", SUB_PROCESSOR, "ea062031-0e34-4ff1-9b6d-eb1059334029", (100, 100), true, "Why: guardrail, every core can wake when real load arrives"),
        s("Parking increase time", SUB_PROCESSOR, "2ddd5a84-5a71-437e-912a-db0b8c788732", park_inc_time, false, "Why: Maximum unparks more cores after one check interval plugged in and two on battery, so a burst that needs cores back never waits on a leftover parking delay; Efficient keeps the Windows 90 ms spacing, so brief spikes do not wake cores for nothing"),
        s("Parking decrease time", SUB_PROCESSOR, "dfd10d17-d5eb-45dd-877a-9a34ddd15c82", park_dec_time, false, "Why: cores stay awake about 300 ms after a burst in Maximum and plugged-in Efficient, so the next burst finds them ready instead of paying to wake them again; Efficient on battery parks sooner, where idle cores should stop costing charge"),
        s("P-core unpark spacing", SUB_PROCESSOR, "4009efa7-e72d-4cba-9edf-91084ea8cbc3", hetero_inc_time, true, "Why: on hybrid CPUs another performance core may come into use after one check interval in Maximum and plugged-in Efficient, as Windows ships it, so parallel work that needs fast cores never waits on a leftover delay; Efficient on battery waits two intervals, so a brief spike does not wake another costly performance core"),
        s("P-core park spacing", SUB_PROCESSOR, "7f2492b6-60b1-45e5-ae55-773f8cd5caec", hetero_dec_time, true, "Why: on hybrid CPUs performance cores stay in use about 300 ms after demand drops in Maximum and plugged-in Efficient, matching the general parking hold, so the next burst finds them ready instead of paying to wake them again; Efficient on battery lets them leave after about 150 ms, where idle performance cores should stop costing charge sooner"),
        s("Parking overutilization %", SUB_PROCESSOR, "943c8cb6-6f93-4227-ad87-e9a3feec08d1", park_overutil, false, "Why: Maximum calls parked cores back once a core is 60% busy plugged in and 75% on battery, so a burst gets help before it saturates; Efficient keeps the Windows 85% point on both sources, and the 90% Power Saver point is never used, so returning work never waits on a nearly saturated core"),
        s("Parking increase policy", SUB_PROCESSOR, "c7be0679-2817-4d69-9d02-519a537ed0c6", park_inc_pol, false, "Why: Maximum unparks as many cores as the burst needs on both sources, so returning work never drips back one core at a time; Efficient does the same plugged in and wakes one eighth of the cores at a time on battery, so a brief spike wakes a share that scales with the machine instead of every core"),
        s("Parking decrease policy", SUB_PROCESSOR, "71021b41-c749-4d21-be74-a00f335d582b", park_dec_pol, false, "Why: Maximum parks one core at a time, so cores do not all leave at once under work that is about to return; Efficient parks as many as are no longer needed, so idle cores stop costing charge promptly, and parking every core at once is never used"),
        s("Parking headroom %", SUB_PROCESSOR, "f735a673-2066-4f80-a0c5-ddee0cf1bf5d", park_headroom, false, "Why: an extra core unparks when even the least busy awake core passes this point, so Maximum plugged in keeps the Windows 20% point and parallel work gets another core early instead of queueing behind a leftover near-100 threshold; on battery and in Efficient the awake set must be genuinely busy first, and the 80% Power Saver point is never used"),
        s("Parking concurrency %", SUB_PROCESSOR, "2430ab6f-a520-44a2-9601-f7f23b5134b1", park_concurrency, false, "Why: the awake core count covers this share of recent activity, so Maximum keeps regularly needed cores unparked at 90% plugged in and 75% on battery instead of waking them again for every burst; Efficient uses 75% plugged in and the Windows 50% on battery, so idle cores park where the saving pays, and 100%, which would resist parking even when idle, is never used"),
        s("Parking distribution %", SUB_PROCESSOR, "4bdaf4e9-d103-46d7-a5f0-6280121616ef", park_distribution, false, "Why: load is spread as if each core carried this share, so Maximum at 50% plugged in and 75% on battery keeps a wider set of cores unparked for parallel work instead of concentrating on a few while returning threads wait to wake the rest; Efficient at 75% plugged in and 90% on battery carries the same load on fewer cores so the rest may park and save, and zero and 100, the spread-everywhere and concentrate-fully extremes, are never used"),
        s("Utility distribution", SUB_PROCESSOR, "e0007330-f589-42ed-a401-5ddb10e785d3", utility_distribution, false, "Why: Maximum plugged in disables utility distribution, so bursty work that shifts quickly across processors is judged on its real per-core load instead of an even-spread prediction that under-reads the burst and lowers requested frequencies; on battery and in Efficient it stays enabled, so steady work spreads across the unparked cores and requested frequencies can drop where the saving pays"),
        s("WPS efficiency score", SUB_PROCESSOR, "5ba7419a-295c-4b02-841b-66799388d6da", wps_efficiency_score, false, "Why: guardrail, the score threshold that decides which cores count as efficient or small stays disabled as Windows ships it in every plan, so a leftover threshold can never reclassify cores by score and fight the scheduling and parking policies above; the hardware core classes decide instead, in both modes on both sources"),
        s("E-core floor when P-cores wake %", SUB_PROCESSOR, "fddc842b-8364-4edc-94cf-c17f60de1c80", ecore_floor_when_p_wakes, false, "Why: when a performance core wakes, Maximum plugged in holds efficient cores at the Windows full performance floor so background work never lags behind, halved on battery; Efficient halves it plugged in and removes the floor on battery, so efficient cores follow their own load instead of being dragged to full state where each wake costs charge"),
        s("Hetero containment", SUB_PROCESSOR, "60fbe21b-efd9-49f2-b066-8674d8e9f423", hetero_containment, false, "Why: guardrail, hetero containment for mixed core classes stays enabled in both modes on both sources as Windows ships it in every plan, so parking decisions stay inside their containment zones and a leftover disabled value can never make parking call back or park the wrong class against the scheduling and unpark policies above"),
        s("Efficiency containment escape %", SUB_PROCESSOR, "6ece9e1f-b6dd-42bf-b1b7-5a512b10c092", containment_escape, false, "Why: guardrail, the utility bar for workload to leave the efficiency containment zone stays at the Windows zero in both modes on both sources, so busy work is never pinned away from the fast cores the scheduling policy chose by a leftover raised threshold"),
        s("Hybrid containment escape %", SUB_PROCESSOR, "12fd031f-53d2-4bf4-ac6d-c699fc9538c7", containment_escape, false, "Why: guardrail, the utility bar for workload to leave the hybrid containment zone stays at the Windows zero in both modes on both sources, so work is never trapped in a containment zone against the scheduling and unpark policies by a leftover raised threshold"),
        s("Efficiency containment busy %", SUB_PROCESSOR, "69439b22-221b-4830-bd34-f7bcece24583", containment_busy, false, "Why: guardrail, the busy threshold for calculating the containment cross from the efficiency zone to the hybrid zone stays at the Windows zero in both modes on both sources, so workload crossing toward the fast cores never waits on a leftover busy bar the scheduling policy never asked for"),
        s("Hybrid containment busy %", SUB_PROCESSOR, "6788488b-1b90-4d11-8fa7-973e470dff47", containment_busy, false, "Why: guardrail, the busy threshold for calculating the containment cross from the hybrid zone to no containment stays at the Windows zero in both modes on both sources, so work leaving containment is never held back by a leftover busy bar against the scheduling and unpark policies"),
        s("Long thread arch lower", SUB_PROCESSOR, "43f278bc-0f8a-46d0-8b31-9a23e615d713", thread_arch_lower, false, "Why: guardrail, the lowest processor architecture class long-running threads may use stays at the Windows zero in both modes on both sources, so a leftover raised lower limit can never bar long work from a whole core class against the scheduling preference"),
        s("Long thread arch upper", SUB_PROCESSOR, "bf903d33-9d24-49d3-a468-e65e0325046a", thread_arch_upper, false, "Why: guardrail, the highest processor architecture class long-running threads may use stays at the Windows 255 in both modes on both sources, so a leftover lowered upper limit can never bar long work from the fast cores the scheduling policy chose"),
        s("Short thread arch lower", SUB_PROCESSOR, "53824d46-87bd-4739-aa1b-aa793fac36d6", thread_arch_lower, false, "Why: guardrail, the lowest processor architecture class short-running threads may use stays at the Windows zero in both modes on both sources, so a leftover raised lower limit can never force every brief burst onto the costly cores against the short-thread preference"),
        s("Short thread arch upper", SUB_PROCESSOR, "828423eb-8662-4344-90f7-52bf15870f5a", thread_arch_upper, false, "Why: guardrail, the highest processor architecture class short-running threads may use stays at the Windows 255 in both modes on both sources, so a leftover lowered upper limit can never bar input and other latency bursts from the fast cores"),
        s("Processor restriction count", SUB_PROCESSOR, "1a98ad09-af22-42ca-8e61-f0a5802c270a", restriction_count, false, "Why: guardrail, the processor restriction count for thread QoS stays at the Windows zero in both modes on both sources, as Windows ships it in every plan, so a leftover count can never restrict that thread class against the scheduling and parking policies above"),
        s("Resource priority E-cores %", SUB_PROCESSOR, "603fe9ce-8d01-4b48-a968-1d706c28fd5c", resource_priority, false, "Why: guardrail, processor resource priority stays at the Windows 100% in both modes on both sources, as Windows ships it in every plan, so a leftover lowered value can never deprioritise a whole core class against the scheduling and parking policies above"),
        s("Resource priority P-cores %", SUB_PROCESSOR, "603fe9ce-8d01-4b48-a968-1d706c28fd5d", resource_priority, true, "Why: guardrail, on hybrid CPUs the performance-core resource priority stays at the Windows 100% in both modes on both sources, as Windows ships it in every plan, so the fast cores the scheduling policy chose are never deprioritised by a leftover lowered value"),
        c2("Resource priority class-2 cores %", SUB_PROCESSOR, "603fe9ce-8d01-4b48-a968-1d706c28fd5e", resource_priority, "Why: guardrail, the third core class Windows 11 exposes keeps the Windows 100% resource priority in both modes on both sources, as Windows ships it in every plan, so no core class is left deprioritised by a leftover lowered value while the others run at full priority"),
        s("Parked perf state E-cores", SUB_PROCESSOR, "447235c7-6a8d-4cc0-8e24-9eaf70b96e2b", parked_perf, false, "Why: Maximum plugged in holds a parked core at the lightest performance state, the maximum target frequency, so when parallel work calls it back it resumes at once instead of ramping from the floor; on battery and in Efficient plugged in the Windows no-preference value stands, and Efficient on battery uses the deepest state, the minimum target frequency, so parked cores cost the least charge"),
        s("Parked perf state P-cores", SUB_PROCESSOR, "447235c7-6a8d-4cc0-8e24-9eaf70b96e2c", parked_perf, true, "Why: on hybrid CPUs Maximum plugged in holds a parked performance core at the lightest performance state, so it resumes at full target frequency when called back; Efficient on battery uses the deepest state, so parked performance cores, the costly ones, sit at the minimum target frequency where the saving pays"),
        s("SMT unpark policy", SUB_PROCESSOR, "b28a6829-c5f7-444e-8f61-10e24e85c532", smt_unpark, false, "Why: Maximum unparks one physical core per returning thread first, so parallel work spreads over whole cores instead of queueing on SMT sibling threads that share one core while other cores stay parked; Efficient keeps the Windows core-group value, so fewer physical cores wake where each wake costs charge, and sequential sibling-first unparking is never used"),
        s("Module unpark policy", SUB_PROCESSOR, "b0deaf6b-59c0-4523-8a45-ca7f40244114", cache_unpark, false, "Why: Maximum unparks round robin among L2 cache modules on both sources, as provisioned High performance systems do, so returning parallel threads spread over separate cache domains first, each with its own cache and bandwidth, instead of packing into one shared L2 while other modules stay parked; Efficient does the same plugged in and unparks sequentially on battery, as provisioned Balanced systems do, so returning work fills one module before waking the next and the rest may stay parked where each wake costs charge"),
        s("Complex unpark policy", SUB_PROCESSOR, "b669a5e9-7b1d-4132-baaa-49190abcfeb6", cache_unpark, false, "Why: Maximum unparks round robin among last-level cache complexes on both sources, so returning parallel threads spread over separate cache domains first instead of packing into one shared cache while other complexes stay parked; Efficient does the same plugged in and unparks sequentially on battery, so returning work fills one complex before waking the next and the rest may stay parked where each wake costs charge"),
        s("Interrupt steering", SUB_INTSTEER, "2bfc24f9-5ea2-4801-8213-3dbae01aa39d", interrupt_steering, false, "Why: Maximum plugged in routes device interrupts to any processor, so storage, network and graphics interrupt work spreads over the whole machine instead of piling onto one pinned core while the rest sit idle; on battery and in Efficient plugged in interrupts go to any unparked processor, so one never wakes a parked core just to service it, and Efficient on battery adds a time delay, so a brief interrupt burst is absorbed by the awake cores before more are called back where each wake costs charge; locking the routing or pinning interrupts to processor 0 or 1 is never used"),
        s("P-core initial perf %", SUB_PROCESSOR, "1facfc65-a930-4bc5-9f38-504ec097bbc0", pcore_initial_perf, true, "Why: a performance core woken from parking starts at full speed in Maximum and plugged-in Efficient, so the burst that called it back is answered at once instead of waiting through a ramp from the Windows half-speed start; Efficient on battery keeps the half-speed start, where a wake means real load that can ramp while saving the start-up heat"),
        s("Latency hint E-cores %", SUB_PROCESSOR, "619b7505-003b-4e82-b7a6-4dd29c300971", latency_hint_e, false, "Why: a mouse release, touch gesture or Enter press hints that latency-sensitive work is coming, so Maximum and plugged-in Efficient raise performance to 99% at once and input never waits on the normal ramp; Efficient on battery raises to 75%, still snappy without spiking every core to full on each click, and zero, which ignores the hints entirely, is never used"),
        s("Latency hint P-cores %", SUB_PROCESSOR, "619b7505-003b-4e82-b7a6-4dd29c300972", latency_hint_p, true, "Why: on hybrid CPUs a latency hint raises performance cores to 99% in Maximum and plugged-in Efficient, matching provisioned hybrid systems instead of the plain half-speed value; Efficient on battery keeps 50%, where short bursts prefer efficient cores and a hint should not spike the costly cores, and zero is never used"),
        c2("Latency hint class-2 cores %", SUB_PROCESSOR, "619b7505-003b-4e82-b7a6-4dd29c300973", latency_hint_p, "Why: the third core class Windows 11 exposes answers a latency hint like the performance cores, 99% in Maximum and plugged-in Efficient instead of the plain Windows half-speed value, while Efficient on battery keeps 50% so a click never spikes every core class to full where each wake costs charge, and zero is never used"),
        s("Latency hint EPP E-cores %", SUB_PROCESSOR, "4b70f900-cdd9-4e66-aa26-ae8417f98173", latency_hint_epp_e, false, "Why: while a latency hint is active the energy preference leans to performance instead of the Windows full-saving value that fights the hint, fully in Maximum and one step from the steady preference in Efficient, so a click or Enter press is answered by the hardware path at once and the lean ends with the hint"),
        s("Latency hint EPP P-cores %", SUB_PROCESSOR, "4b70f900-cdd9-4e66-aa26-ae8417f98174", latency_hint_epp_p, true, "Why: on hybrid CPUs a latency hint leans performance cores fully to performance in Maximum and one step in plugged-in Efficient; Efficient on battery keeps the steady saving lean, where short bursts prefer efficient cores and a hint should not spike the costly cores, and the Windows full-saving value is never used"),
        c2("Latency hint EPP class-2 cores %", SUB_PROCESSOR, "4b70f900-cdd9-4e66-aa26-ae8417f98175", latency_hint_epp_p, "Why: while a latency hint is active the third core class leans to performance like the performance cores, fully in Maximum and one step in plugged-in Efficient, instead of the Windows full-saving value that fights the hint; Efficient on battery keeps the steady saving lean, and the full-saving value is never used"),
        s("Latency hint unpark E-cores %", SUB_PROCESSOR, "616cdaa5-695e-4545-97ad-97dc2d1bdd88", latency_hint_unpark, false, "Why: while a mouse, touch or Enter latency hint is active, Maximum plugged in keeps every core unparked so the work the hint precedes never waits for parked cores to be called back; on battery and in Efficient the Windows half stays unparked, enough to answer input and parallel interface work at once while the rest may stay parked where each wake costs charge, and zero is never used"),
        s("Latency hint unpark P-cores %", SUB_PROCESSOR, "616cdaa5-695e-4545-97ad-97dc2d1bdd89", latency_hint_unpark, true, "Why: on hybrid CPUs a latency hint keeps every performance core unparked in Maximum plugged in and half of them otherwise, matching provisioned hybrid systems instead of the plain zero value, so a click or Enter press never waits on parked performance cores and a leftover tweak can never leave a hint waking none of them"),
        s("Duty cycling", SUB_PROCESSOR, "4e4450b3-6179-4e91-b8f1-5bb9938f81a1", duty_cycling, false, "Why: guardrail, duty cycling caps performance by forcing the processor idle for slices of time, so it stays disabled in both modes on both sources as Windows ships it in every plan; performance and idle states scale smoothly where duty cycling only stutters, and Efficient saves through the preference, parking and idle states instead"),
        s("Allow throttle states", SUB_PROCESSOR, "3b04d4fd-1cc7-4f23-ab1c-d1337819c4bb", throttle_states, false, "Why: Maximum plugged in turns legacy throttle states off, so stop-clock throttling below the normal performance states can never cap or chop work while power is free, while idle states still let heat leave; on battery and in Efficient they stay Automatic as Windows ships them, used only when power efficient, and forced On is never used"),
        s("Standby timeout s", SUB_SLEEP, "29f6c1db-86da-48c5-9fdb-f2b67b1f44da", standby, false, "Why: Maximum plugged in follows your sleep timer, never by default; on battery it follows your battery sleep timer inside the 30 minute guardrail, so even Maximum always sleeps on battery; Efficient follows your plugged-in and battery sleep timers, never on neither source"),
        s("Monitor timeout s", SUB_VIDEO, "3c0bc021-c8a8-4e07-a973-6b14cbcb2b7e", monitor, false, "Why: Maximum plugged in follows your screen-off timer, never by default, independent of sleep; on battery it follows your battery screen timer inside the 10 minute guardrail, because the panel is the biggest battery cost; Efficient follows your plugged-in and battery screen timers"),
        s("Adaptive display timeout", SUB_VIDEO, "90959d22-d6a1-49b9-af93-bce885ad335b", adaptive_display, false, "Why: input shortly after the screen turns off proves the user is still there, so Maximum and plugged-in Efficient let Windows extend the display timeout instead of repeatedly blanking on a present user; Efficient on battery keeps the timeout exact, because the panel is the biggest battery cost"),
        s("Allow display requests", SUB_VIDEO, "a9ceb8da-cd46-44fb-a98b-02af69de4623", app_keep_awake, false, "Why: guardrail, a video player or presentation can keep the screen from dimming or turning off mid-playback in both modes on both sources, so work the user explicitly started is never blanked by a leftover tweak; the display timeout still governs every idle minute nobody asked to keep"),
        s("Lock screen timeout s", SUB_VIDEO, "8ec4b3a5-6868-48c2-be75-4f3044be88a7", lock_display, false, "Why: a locked machine has nobody using it, so the lock screen turns off in 5 minutes plugged in for Maximum and 60 seconds otherwise, never staying lit forever wasting power and showing notifications to anyone walking past"),
        s("Disk timeout s", SUB_DISK, "6738e2c4-e8a5-4a42-b16a-e040e769756e", disk, false, "Why: minutes, not seconds; spin-down pays slowly and wake latency is real"),
        s("Disk maximum power %", SUB_DISK, "51dea550-bb38-4bc4-991b-eacf37be5ec8", disk_max_power, false, "Why: guardrail, the disk maximum power level stays at 100% in both modes on both sources, as Windows ships it, so a leftover lowered ceiling can never cap storage speed under real work; Efficient saves when the disk is idle through its timeout and link settings, not by slowing it while it works and stretching the job out"),
        s("Disk burst ignore s", SUB_DISK, "80e3c60e-bb94-4ad8-bbe0-0d3195efc663", disk_burst_ignore, false, "Why: Maximum never spins the disk down, so no disk activity is ignored on either source and a leftover large value can never change how activity counts; Efficient mirrors the Windows Balanced pair, nothing ignored plugged in and the shipped 30 second allowance on battery, never more, so aggressive spin-down on battery stays bounded"),
        s("AHCI link power", SUB_DISK, "0b2d69d7-a2a1-449c-9680-f91c70521c60", ahci_link, false, "Why: Maximum plugged in keeps SATA links Active so storage never pays a wake-up delay; idle-link saving steps up only on battery or in Efficient, and the deepest DEVSLP state is never used, so wake stalls stay out"),
        s("AHCI adaptive idle ms", SUB_DISK, "dab60367-53fe-4fbc-825e-521d069d2456", ahci_adaptive, false, "Why: Maximum plugged in keeps the SATA link to the shallow partial state only, and on battery waits 1 second of true idle before the deeper slumber state, so bursty storage work never pays the slow slumber wake between short pauses; Efficient waits 100 ms on both sources, so the saving arrives promptly without slumbering on every brief gap between I/O"),
        s("Primary NVMe idle ms", SUB_DISK, "d639518a-e56d-4345-8af2-b9f32fb26109", nvme_primary, false, "Why: Maximum waits 1 second plugged in and 200 ms on battery before the NVMe drive starts sleeping, so bursty work does not pay wake latency after every short pause; Efficient keeps the Windows 200/100 ms defaults where the saving pays, and zero is never used"),
        s("Secondary NVMe idle ms", SUB_DISK, "d3d55efd-c1ff-424e-9dc3-441be7833010", nvme_secondary, false, "Why: Maximum waits 5 seconds plugged in and 2 seconds on battery before deeper NVMe idle, so a second drive or a longer pause stays responsive; Efficient keeps the Windows 2000/1000 ms defaults, and a truly idle drive still sleeps within seconds in both modes"),
        s("Primary NVMe latency ms", SUB_DISK, "fc95af4d-40e7-4b6d-835a-56d131dbc80e", nvme_primary_latency, false, "Why: Maximum caps the NVMe wake budget at 15 ms on both sources, so an idle drive only picks a shallow sleep state and the first work after a pause never waits on a deep wake; Efficient keeps the Windows 15/50 ms defaults where the saving pays, and zero is never used, so idle saving is bounded, not blocked"),
        s("Secondary NVMe latency ms", SUB_DISK, "dbc9e238-6de9-49e3-92cd-8c2b4946b472", nvme_secondary_latency, false, "Why: Maximum caps the deeper NVMe wake budget at 50 ms, so a longer idle still cannot pick a state whose wake stalls returning work; Efficient keeps the Windows 100 ms default on both sources, and the 200 ms Power Saver depth is never used"),
        s("NVMe idle background work", SUB_DISK, "fc7372b6-ab2d-43ee-8797-15e9841f2cca", nvme_noppme, false, "Why: plugged in, an idle NVMe drive may briefly exceed its idle power cap to finish its own background work such as trim, as Windows ships it in every plan, so maintenance never competes with returning work or waits on a leftover Off; on battery the idle cap is never exceeded, so a sleeping drive cannot spend charge above its idle budget"),
        s("Hibernate timeout s", SUB_SLEEP, "9d7815a6-7ee4-497e-8888-515a05f02364", hibernate, false, "Why: hibernate after standby so a sleeping machine stops draining"),
        s("Wake timers", SUB_SLEEP, "bd3b718a-0680-4d9d-8ab2-e1d2b4ac806d", wake, false, "Why: important wakes only on AC for updates; nothing wakes it on battery"),
        s("Unattended sleep timeout s", SUB_SLEEP, "7bc4a2f9-d8fc-4469-b07b-33eb785aaca0", unattended, false, "Why: after a wake nobody is sitting at, Maximum on AC never re-sleeps mid-update; on battery both modes sleep again in 5 minutes so a wake in a bag cannot drain or heat"),
        s("Hybrid sleep", SUB_SLEEP, "94ac6d29-73ce-41a6-809f-6363ba21b47e", hybrid_sleep, false, "Why: plugged in, sleep also saves the session to disk so a power cut cannot lose it; on battery off, so a closed lid sleeps at once with no long disk write"),
        s("Allow Away Mode", SUB_SLEEP, "25dfa149-5dd1-4736-b5ab-e8a37b5b8187", away_mode, false, "Why: guardrail, Away Mode is a legacy half-awake state with the screen off but the machine still running; disabled in both modes on both sources, so sleep always means sleep and no program can keep a bagged machine draining and heating"),
        s("Remote files sleep", SUB_SLEEP, "d4c1d4c8-d5cc-43d3-b83e-fc51215cb04d", remote_open_sleep, false, "Why: Maximum blocks automatic sleep while any remote network file is open on either source, and Efficient does the same plugged in, so a shared-folder session is never cut by the idle timer; Efficient on battery lets the machine sleep when open remote files are unchanged since opening, so a forgotten share cannot drain charge, while a changed remote file blocks automatic sleep in every mode on every source"),
        s("Password on wake", SUB_NONE, "0e796bdb-100d-47d6-a2d5-f7d2daa51f51", password_on_wake, false, "Why: guardrail, waking from sleep asks for sign-in in both modes on both sources, so an opened lid never hands an open session to whoever picked the machine up; it is the Windows default a previous tweak may have left off"),
        s("Allow standby states", SUB_SLEEP, "abfc2519-3608-4c2a-94ea-171b0ed546ab", allow_standby, false, "Why: guardrail, real sleep states stay available in both modes on both sources, so lid close, timers and the power button enter fast sleep instead of falling back to slow hibernate-only behaviour a previous tweak may have forced"),
        s("Allow system requests", SUB_SLEEP, "a4b195f5-8225-47d8-8012-9d41369786e2", app_keep_awake, false, "Why: guardrail, a download, render, backup or stream can ask idle sleep to wait until the work finishes, in both modes on both sources, so a leftover tweak never cuts work the user explicitly started; the sleep timer still governs every idle minute nobody asked to keep"),
        s("Execution request timeout s", SUB_IDLE_RESILIENCY, "3166bc41-7e98-4e03-b34e-ec0f5f2b218e", exec_request, false, "Why: in Modern Standby, an app holding an execution-required request keeps the machine out of the deepest standby state while its background work finishes; Maximum waits indefinitely plugged in and the Windows 300 seconds on battery, as Windows ships it, so started work is never cut by a leftover zero that disables such requests, while Efficient bounds the wait to 600 seconds plugged in and 120 on battery, so a stuck request can never hold a bagged machine out of deep standby draining and heating"),
        s("Disconnected standby mode", SUB_NONE, "68afb2d9-ee95-47a8-8f50-4115088073b1", disconnected_standby, false, "Why: guardrail, disconnected standby stays Normal in both modes on both sources, as Windows ships it, so a leftover Aggressive value can never make standby behave more aggressively than either mode asked for; Efficient saves through its bounded sleep, hibernate and wake timers instead"),
        s("Power plan type", SUB_NONE, "245d8541-3943-4422-b025-13a784f679b7", plan_type, false, "Why: guardrail, the plan keeps the Balanced personality in both modes on both sources, as the Balanced scheme both modes are built from ships it, so a leftover High performance or Power saver label can never make Windows, drivers and apps apply derived defaults that fight the mode, and Modern Standby machines, which only allow Balanced or Balanced-derived plans, keep working; the explicit settings in this table, not the label, do the performance and the saving"),
        s("IO coalescing timeout ms", SUB_IDLE_RESILIENCY, "c36f0eb4-2988-4a70-8eee-0884fc2c2433", io_coalescing, false, "Why: pending IO in standby may be stored up and completed together for this long instead of waking the machine for each piece; plugged in nothing is ever deferred in either mode, as Windows ships it, Efficient keeps the shipped 60 seconds on battery so standby stays in deep idle longer where each wake costs charge, and Maximum bounds the battery wait to 10 seconds so background sync still completes promptly, with a leftover value above the shipped minute never used"),
        p("Lid action", SUB_BUTTONS, "5ca83367-6e45-459f-a27b-476b1d01c936", lid, false, "Why: lid do-nothing only plugged in and docked; on battery closed always sleeps, no heat in a bag"),
        p("Lid open action", SUB_BUTTONS, "99ff10e7-23b1-4c07-a9d1-5c3206d741b4", lid_open, false, "Why: guardrail, opening the lid turns the display on in both modes on both sources, as Windows ships it, so returning to the machine never meets a black screen that looks dead; a closed lid in a bag cannot trigger it, and sign-in on wake still guards the session"),
        s("Power button action", SUB_BUTTONS, "7648efa3-dd9c-4e3e-b566-50f929386280", button_sleep, false, "Why: a short press sleeps, so an accidental press can never shut the machine down or cut the session; shutdown stays a deliberate Start menu click"),
        s("Sleep button action", SUB_BUTTONS, "96996bc0-ad50-47ec-923b-6f41874dd9eb", button_sleep, false, "Why: the sleep button only ever sleeps, never hibernates or shuts down by surprise"),
        s("Forced shutdown", SUB_BUTTONS, "833a6b62-dfa4-46d1-82f8-e09e34d029d6", forced_shutdown, false, "Why: guardrail, forced shutdown stays off in both modes on both sources, so if a button or lid action is ever set to shut down, it is a normal shutdown that lets open documents save or prompt instead of a forced one that discards unsaved work a previous tweak may have armed"),
        s("Start menu power button", SUB_BUTTONS, "a7066653-8d6c-40a8-910e-a1f54b84c7e5", start_button, false, "Why: guardrail, the Start menu power button shuts down in both modes on both sources, because the physical buttons only sleep and this deliberate click is the one real shutdown path; a leftover Sleep or Hibernate value would leave a machine believed off merely sleeping, draining and heating in a bag, and with forced shutdown off it stays a normal shutdown that lets open documents save or prompt"),
        p("Energy Saver threshold %", SUB_ENERGYSAVER, "e69653ca-cf7f-4f05-aa73-cb833fa90ad4", es, false, "Why: never on AC; Maximum guard at the level chosen in Settings, 20% battery by default, Efficient at its chosen level, half charge by default"),
        p("Energy Saver brightness %", SUB_ENERGYSAVER, "13d09884-f74e-474a-a852-b6bde8ad03a8", (100, 100), false, "Why: no double-dim on top of the plan brightness already chosen"),
        p("Plan brightness %", SUB_VIDEO, "aded5e82-b909-4619-9949-f5d71dac0bcb", bright, false, "Why: bright plugged in, bounded on battery where the panel drains most"),
        p("Dim display after s", SUB_VIDEO, "17aaa29b-8b43-4b94-aafe-35f64daaf1ee", dim_after, false, "Why: dims halfway to screen-off so an idle panel stops draining at full brightness, and warns before it turns off; never dims where the screen never turns off"),
        p("Dimmed brightness %", SUB_VIDEO, "f1fbfde2-a960-4165-9f88-50667911ce96", dim_level, false, "Why: Efficient on battery dims to the level chosen in Settings, 40% by default and bounded to 20-60% so it is never near-black and never so high the dim saves nothing, and every dim value is capped below the normal brightness for that source so an idle screen can never brighten instead of dimming"),
        p("Adaptive brightness", SUB_VIDEO, "fbd9aa66-9553-4097-ba44-ed6e9d65eab8", adaptive_brightness, false, "Why: Maximum keeps brightness exact with no sensor fighting the plan; Efficient follows room light on battery only, so a dark room dims the panel and saves charge"),
        s("Advanced Color quality bias", SUB_VIDEO, "684c3e69-a4f7-4014-8754-d45179a56167", advanced_color_bias, false, "Why: Maximum biases an Advanced Color display to visual quality on both sources, so HDR and wide-gamut work never sit in a leftover battery-life bias; Efficient keeps visual quality plugged in and biases to battery life only on battery, where the panel pipeline is a steady drain"),
        s("Presence dim after s", SUB_PRESENCE, "cf8c6097-12b8-4279-bbdd-44601ee5209d", presence_dim, false, "Why: where a presence sensor dims the screen when you look away, Maximum waits 30 seconds plugged in and 15 on battery so a brief look at notes or a second screen never dims work, while Efficient waits 15 seconds plugged in and keeps the Windows 5 seconds on battery where the panel drains charge; zero is never used, so adaptive dimming the user turned on is never defeated"),
                s("Presence display off after s", SUB_PRESENCE, "ee16691e-6ab3-4619-bb48-1c77c9357e5a", presence_display, false, "Why: where a presence sensor turns the display off when you look away, it waits well past the dim timeout first, 120 seconds plugged in and 60 on battery in Maximum and 60 plugged in and 30 on battery in Efficient, so the screen dims as a warning long before it goes dark and a long look at notes or a second screen never blanks work, while a lit panel nobody is watching still stops draining charge; zero is never used, so the feature you turned on is never defeated or made instant"),
        s("Presence away dim after s", SUB_PRESENCE, "a79c8e0e-f271-482d-8f8a-5db9a18312de", presence_away_dim, false, "Why: where a presence sensor reports you have left, the screen dims sooner than for a mere look away, 15 seconds plugged in and 10 on battery in Maximum and 10 plugged in and 5 on battery in Efficient, because nobody is there to read it, while still waiting long enough that a sensor misreading a still user never dims work instantly; zero is never used, so the feature you turned on is never defeated"),
        s("Presence away display off after s", SUB_PRESENCE, "0a7d6ab6-ac83-4ad1-8282-eca5b58308f3", presence_away_display, false, "Why: where a presence sensor reports you have left, the display turns fully off well past the away dim first, 60 seconds plugged in and 30 on battery in Maximum and 30 plugged in and 15 on battery in Efficient, sooner than the look-away timeout because nobody is watching, so a lit panel in an empty room stops draining charge while the dim still warns a misread still user long before it goes dark; zero is never used, so the feature you turned on is never defeated or made instant"),
        s("USB selective suspend", SUB_USB, "48e6b7a6-50f5-4782-a5d4-53bb8f07e226", usb, false, "Why: off plugged in so peripherals never drop; on when saving, idle ports cost power"),
        s("USB 3 link power", SUB_USB, "d4e98f31-5ffe-4ce1-be31-1b38b384c009", usb3_link, false, "Why: Maximum plugged in keeps USB 3 links awake so storage, audio and input never drop or stutter; saving steps up only on battery or in Efficient, and never to maximum, whose aggressive timeouts cause disconnects"),
        s("USB hub suspend timeout ms", SUB_USB, "0853a681-27c8-4100-a2fd-82013e970683", usb_hub_timeout, false, "Why: Maximum waits 5 seconds of true idle plugged in and 1 second on battery before a USB hub may suspend, so bursty audio, input and storage behind a hub or dock never pay a hub wake or drop between short pauses; Efficient waits 1 second plugged in and 100 ms on battery, so the saving arrives promptly without suspending on every brief gap, and zero is never used"),
        s("PCIe link state", SUB_PCIE, "ee12f906-d277-404b-b6da-e5fa1a576df5", pcie, false, "Why: off plugged in for GPU/NVMe latency; moderate saving otherwise, never maximum"),
        s("Wi-Fi power saving", SUB_WIFI, "12bbebe6-58d6-4636-95bb-3217ef867c1a", wifi, false, "Why: full speed plugged in; medium on battery, maximum saving risks ping and drops"),
        s("Device idle policy", SUB_NONE, "4faab71a-92e5-4726-b531-224559672d19", device_idle, false, "Why: Maximum uses the performance device idle timeouts on both sources, so a device is never powered down early under work that is about to return to it; Efficient does the same plugged in and uses the conservation timeouts on battery, where an idle device should stop costing charge sooner, and device idle itself is never disabled"),
        s("Integrated graphics plan", SUB_IGPU, "3619c3f2-afb2-4afc-b0e9-e7fef372de36", igpu_plan, false, "Why: Maximum plugged in sets the integrated graphics power plan to maximum performance where the driver exposes one, so the desktop, video and light 3D on the integrated GPU never sit in a leftover maximum-battery-life state while power is free, and balanced on battery, where it is usually the display GPU; Efficient uses balanced plugged in and maximum battery life on battery, where the integrated GPU is a steady drain; per-app GPU preference still decides which GPU an app runs on and a discrete GPU is untouched"),
        s("Video playback quality bias", SUB_MULTIMEDIA, "10778347-1370-4ee0-8bbd-33bdacaade49", video_bias, false, "Why: performance bias wherever quality is the point; power-saving bias only for Efficient on battery, where long video playback drains the charge"),
        s("When playing video", SUB_MULTIMEDIA, "34c7b99f-9a6d-4b3c-8dc7-b6693b78cef4", video_playing, false, "Why: Maximum plugged in optimizes video quality, balanced on battery; Efficient balances plugged in and optimizes power savings only on battery"),
        s("When sharing media", SUB_MULTIMEDIA, "03680956-93bc-4294-bba6-4e0f09bb717f", media_sharing, false, "Why: Maximum plugged in prevents idle sleep so streaming or sharing is never cut mid-session; on battery and in Efficient the machine may sleep, so sharing never keeps a bagged laptop awake draining, and legacy Away Mode is never used"),
        s("Background slideshow", SUB_DESKTOP, "309dce9b-bef4-4119-9921-a851fb12f0f4", slideshow, false, "Why: never turns a slideshow on; Maximum lets a chosen slideshow rotate on both sources, Efficient pauses it on battery only, where wallpaper churn saves nothing and costs charge"),
        // Battery guardrails, same in both modes: warn early, never yank the
        // session at low charge, warn once more at the reserve level, and
        // at critical charge hibernate so work survives with near-zero
        // drain. The ladder stays ordered, chosen low level (10-30%) above
        // reserve 7% above critical 5%, so each warning lands before the
        // next step instead of all at once. The critical level never goes
        // below 5%: a worn battery gauge reads high, and a lower floor
        // risks an abrupt power cut with unsaved work.
        p("Low battery level %", SUB_BATTERY, "8183ba9a-e910-48da-8769-14ae6dc1170a", low_battery, false, "Why: guardrail, warning at the level chosen in Settings, 10% by default and never later than 10%, leaves time to plug in or save work; a fast-draining or worn battery can ask for the warning earlier, up to 30%"),
        p("Low battery warning", SUB_BATTERY, "bcded951-187b-4d05-bccc-f7e51960c258", (1, 1), false, "Why: guardrail, the low-battery warning is always shown"),
        p("Low battery action", SUB_BATTERY, "d8742dcb-3e6a-4b3c-b3fe-374623cdcf06", (0, 0), false, "Why: guardrail, low charge warns only; the session is never cut at the warning level"),
        p("Reserve battery level %", SUB_BATTERY, "f3c5027d-cd16-4930-aa6b-90db844a8f00", (7, 7), false, "Why: guardrail, a final reserve warning at 7% between the low warning and the 5% critical hibernate, so the last chance to plug in or save is never silently skipped"),
        p("Critical battery level %", SUB_BATTERY, "9a66d8d7-4ff7-4ef9-b5a2-5a326ca2a469", (5, 5), false, "Why: guardrail, never below 5%; a worn gauge reads high and a lower floor risks abrupt power loss"),
        p("Critical battery warning", SUB_BATTERY, "5dbb7c9f-38e9-40d2-9749-4f8a0e9f640f", (1, 1), false, "Why: guardrail, the critical-battery warning is always shown, so the 5% hibernate never arrives without a visible last warning a previous tweak may have silenced"),
        p("Critical battery action", SUB_BATTERY, "637ea02f-bbcb-4015-8e2c-a1c7b9c0b546", (2, 2), false, "Why: guardrail, critical charge hibernates so work survives and drain stops, instead of sleep drain or shutdown loss"),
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
/// All wildcard matches, newest first. Discovery tries each until
/// one exists: a partial update folder without the exe must not
/// hide an older folder that has it.
pub fn resolve_wildcard_paths(path: &str, list_dir: &dyn Fn(&str) -> Vec<String>) -> Vec<String> {
    if !path.contains('*') {
        return vec![path.to_string()];
    }
    // One wildcard segment, either "*" or a prefix form like "app-*".
    let Some(star) = path.find('*') else {
        return Vec::new();
    };
    let seg_start = path[..star].rfind('\\').map(|i| i + 1).unwrap_or(0);
    let seg_end = path[star..]
        .find('\\')
        .map(|i| star + i)
        .unwrap_or(path.len());
    let segment = &path[seg_start..seg_end];
    let Some((prefix, suffix)) = segment.split_once('*') else {
        return Vec::new();
    };
    if suffix.contains('*') {
        return Vec::new();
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
        return Vec::new();
    }
    let version_key = |name: &str| -> Vec<u64> {
        name.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    names.sort_by(|a, b| version_key(b).cmp(&version_key(a)).then_with(|| b.cmp(a)));
    names
        .into_iter()
        .map(|name| {
            if rest.is_empty() {
                format!("{parent}\\{name}")
            } else {
                format!("{parent}\\{name}\\{rest}")
            }
        })
        .collect()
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
            let path = resolve_wildcard_paths(&expanded, list_dir)
                .into_iter()
                .find(|p| exists(p));
            if let Some(path) = path {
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
    pub hive: std::borrow::Cow<'static, str>,
    pub key: String,
    pub value: String,
    pub val: Option<RegVal>,
    pub label: String,
}

/// MMCSS settings key, as Microsoft documents it. One shared constant
/// for the write plan and the rollback allowlist, so the two can never
/// drift apart and make the app reject its own backup.
pub const MMCSS_KEY: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";

/// Processor scheduling key holding Win32PrioritySeparation. Shared
/// the same way as MMCSS_KEY: the write plan and the rollback
/// allowlist must never drift apart.
pub const PRIORITY_CONTROL_KEY: &str = r"SYSTEM\CurrentControlSet\Control\PriorityControl";

/// Per-app GPU preference key. Shared the same way: the platform layer
/// writes it, the rollback allowlist must accept it.
pub const GPU_PREF_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

/// Global DirectX graphics switches value in the same key: one
/// semicolon list holding several independent flags (windowed-games
/// flip model, Auto HDR, variable refresh rate), so it must always
/// be merged, never overwritten whole.
pub const DIRECTX_GLOBAL_VALUE: &str = "DirectXUserGlobalSettings";

/// Merge the windowed-games flip-model flag into the current
/// DirectXUserGlobalSettings string. Microsoft documents the
/// Optimizations for windowed games switch as moving DirectX 10/11
/// windowed and borderless games from the legacy blt presentation
/// model to the flip model, reducing frame latency and enabling
/// Auto HDR and variable refresh rate on supported displays; the
/// switch is stored as SwapEffectUpgradeEnable=1 in this string,
/// and a per-app opt-out in Settings still overrides it. Every
/// other flag already in the string (Auto HDR, variable refresh
/// rate, anything a newer Windows adds) is kept exactly, in order;
/// only this one flag is set, and a duplicated flag collapses to
/// the single set value.
pub fn merge_directx_global_settings(current: Option<&str>) -> String {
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
                out.push_str("SwapEffectUpgradeEnable=1;");
                set = true;
            }
        } else {
            out.push_str(token);
            out.push(';');
        }
    }
    if !set {
        out.push_str("SwapEffectUpgradeEnable=1;");
    }
    out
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

/// Browser GPU preference for a mode and power source, as the Windows
/// GpuPreference value: 0 system default, 1 power saving (integrated),
/// 2 high performance (discrete). The preference itself has no AC/DC
/// form in Windows, so the choice is resolved at apply time from the
/// current source and named honestly in the log; re-applying after a
/// plug change moves it. Smart (0) is the default: discrete only where
/// power is free (Maximum plugged in, where a browser left on a weak
/// integrated GPU can stall on video and canvas), integrated on
/// battery in both modes so the discrete GPU can sleep, and the system
/// default in Efficient plugged in. Discrete in Maximum (1) keeps the
/// discrete GPU in Maximum on battery too, for users who chose speed
/// over drain. Integrated always (2) never wakes the discrete GPU for
/// a browser. Without a hybrid pair there is nothing to choose, so
/// only the discrete request (which Windows maps to the best adapter)
/// or the system default is ever written, never a fake integrated pin.
pub fn browser_gpu_pref(mode: Mode, cfg: &Config, on_ac: Option<bool>, hybrid: bool) -> u32 {
    let integrated = if hybrid { 1 } else { 0 };
    match cfg.browser_gpu_preference {
        2 => integrated,
        1 => {
            if mode == Mode::Maximum {
                2
            } else {
                integrated
            }
        }
        _ => match (mode, on_ac) {
            (Mode::Maximum, Some(false)) => integrated,
            (Mode::Maximum, _) => 2,
            (Mode::Efficient, Some(false)) => integrated,
            (Mode::Efficient, _) => 0,
        },
    }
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
            hive: "HKCU".into(),
            key: r"Software\Microsoft\GameBar".into(),
            value: "AutoGameModeEnabled".into(),
            val: d(1),
            label: "Game Mode on".into(),
        },
        RegWrite {
            hive: "HKCU".into(),
            key: r"Software\Microsoft\GameBar".into(),
            value: "AllowAutoGameMode".into(),
            val: d(1),
            label: "Game Mode allowed".into(),
        },
        RegWrite {
            hive: "HKCU".into(),
            key: r"System\GameConfigStore".into(),
            value: "GameDVR_Enabled".into(),
            val: d(0),
            label: "Game DVR capture off".into(),
        },
        RegWrite {
            hive: "HKCU".into(),
            key: r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR".into(),
            value: "AppCaptureEnabled".into(),
            val: d(0),
            label: "App capture off".into(),
        },
        // Windowed-games flip model on in both modes: the flip
        // model presents frames without the legacy blt copy, so it
        // lowers latency in Maximum and does less copy work in
        // Efficient, and it is what lets variable refresh rate
        // work in borderless games. The planned string is only the
        // one flag; the platform layer merges it into the current
        // DirectXUserGlobalSettings before writing, so Auto HDR
        // and variable-refresh choices in the same string are
        // never clobbered, rollback restores the whole previous
        // string, and the per-app opt-out in Settings still wins
        // for any game it breaks. Restart the game to take effect,
        // as Microsoft documents.
        RegWrite {
            hive: "HKCU".into(),
            key: GPU_PREF_KEY.into(),
            value: DIRECTX_GLOBAL_VALUE.into(),
            val: Some(RegVal::Str("SwapEffectUpgradeEnable=1;".into())),
            label: "Windowed games flip model on (restart game)".into(),
        },
        // Multimedia Class Scheduler (MMCSS) guardrails. Microsoft
        // documents SystemResponsiveness as the CPU percentage guaranteed
        // to low-priority tasks while multimedia threads are boosted:
        // values below 10 clamp to 20 and 100 disables MMCSS entirely, so
        // the common tweak values 0 and 100 never do what their guides
        // claim. Maximum uses the documented minimum 10, Efficient the
        // Windows 20. NetworkThrottlingIndex caps non-multimedia network
        // traffic while MMCSS is active (default 10 packets/ms, documented
        // range 1-70, FFFFFFFF disables the protection): Maximum raises
        // it to the documented maximum 70 instead of disabling it, so
        // audio keeps its protection, and Efficient restores 10. The
        // network value takes effect after a restart, as Microsoft
        // documents; the write and read-back still verify at once.
        RegWrite {
            hive: "HKLM".into(),
            key: MMCSS_KEY.into(),
            value: "SystemResponsiveness".into(),
            val: d(if max { 10 } else { 20 }),
            label: if max {
                "Multimedia CPU reserve 10%".into()
            } else {
                "Multimedia CPU reserve 20%".into()
            },
        },
        RegWrite {
            hive: "HKLM".into(),
            key: MMCSS_KEY.into(),
            value: "NetworkThrottlingIndex".into(),
            val: d(if max { 70 } else { 10 }),
            label: if max {
                "Network throttle cap raised (restart)".into()
            } else {
                "Network throttle cap default (restart)".into()
            },
        },
        // Foreground scheduling guardrail. Microsoft documents
        // Win32PrioritySeparation as a 6-bit mask (range 0x0-0x3F,
        // default 0x2): on a workstation the default means short,
        // variable processor intervals with foreground threads
        // getting three times the processor time of background
        // threads, the same behaviour the Programs choice in
        // Performance Options sets explicitly as 0x26. The
        // Background services choice sets 0x18 (long, fixed,
        // equal), and the common tweak mistake of typing decimal
        // 26 for hex 0x26 lands on 0x1A, which behaves the same
        // long-and-fixed way, so a leftover value can quietly take
        // the foreground share away from the window in use. Both
        // modes are interactive modes, so both restore the
        // documented default 2; no other value is ever written,
        // because no other value is proven better and Efficient
        // saves through preference and parking, not by starving
        // the foreground. The value is read at startup, so the
        // label names the restart; write and read-back verify at
        // once, and rollback restores the previous value.
        RegWrite {
            hive: "HKLM".into(),
            key: PRIORITY_CONTROL_KEY.into(),
            value: "Win32PrioritySeparation".into(),
            val: d(2),
            label: "Foreground scheduling default (restart)".into(),
        },
    ];
    if cfg.apply_browser_policies {
        // Browser speed policies, written explicitly per mode instead
        // of removing them in Maximum: a removed policy leaves the
        // user's own saver choices in force, so Maximum could still
        // discard tabs and throttle frame rate. Maximum turns Memory
        // Saver and Battery Saver off and stops intensive background
        // timer throttling (background JavaScript timers coalesced to
        // once a minute after five hidden minutes, which stalls web
        // apps left in a background tab); Efficient turns them on at
        // the chosen Memory Saver level (balanced by default, not the
        // maximum-savings level that inactivates tabs soonest) and
        // Battery Saver only below its low-battery threshold, the
        // current documented value (2 is deprecated and treated as
        // below-threshold since Chrome 121). Background mode stays off
        // in both modes: a browser left running after its last window
        // costs memory for a faster reopen only. Hardware acceleration
        // is forced on only when the user left that switch on, because
        // software rendering burns CPU in both modes; off removes the
        // policy and returns the choice to the browser. Every value
        // is read back after writing and captured in the rollback
        // snapshot; browsers need a restart to pick them up.
        let saver = 1;
        let bg = 0;
        let hardware_accel = if cfg.browser_hardware_acceleration {
            d(1)
        } else {
            None
        };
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
                ("HighEfficiencyModeEnabled", d(if max { 0 } else { saver })),
                (
                    "MemorySaverModeSavings",
                    d(if max {
                        0
                    } else {
                        cfg.efficient_memory_saver_level.min(2)
                    }),
                ),
                ("BatterySaverModeAvailability", d(if max { 0 } else { 1 })),
                ("BackgroundModeEnabled", d(bg)),
                (
                    "IntensiveWakeUpThrottlingEnabled",
                    d(if max { 0 } else { 1 }),
                ),
                ("HardwareAccelerationModeEnabled", hardware_accel.clone()),
            ] {
                w.push(RegWrite {
                    hive: "HKLM".into(),
                    key: key.into(),
                    value: value.into(),
                    val: v,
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
                    ("IntensiveWakeUpThrottlingEnabled", if max { 0 } else { 1 }),
                ] {
                    w.push(RegWrite {
                        hive: "HKLM".into(),
                        key: edge.into(),
                        value: value.into(),
                        val: d(v),
                        label: format!("Edge policy {value}"),
                    });
                }
                w.push(RegWrite {
                    hive: "HKLM".into(),
                    key: edge.into(),
                    value: "HardwareAccelerationModeEnabled".into(),
                    val: hardware_accel.clone(),
                    label: "Edge policy HardwareAccelerationModeEnabled".into(),
                });
                // Below 166: the EfficiencyMode pair. The new-generation
                // value is removed so both generations are never set at once.
                w.push(RegWrite {
                    hive: "HKLM".into(),
                    key: edge.into(),
                    value: "EfficiencyModeEnabled".into(),
                    val: if max { None } else { d(1) },
                    label: "Edge efficiency enabled".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM".into(),
                    key: edge.into(),
                    value: "EfficiencyMode".into(),
                    val: if max { None } else { d(5) },
                    label: "Edge efficiency mode".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM".into(),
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
                    ("IntensiveWakeUpThrottlingEnabled", if max { 0 } else { 1 }),
                ] {
                    w.push(RegWrite {
                        hive: "HKLM".into(),
                        key: edge.into(),
                        value: value.into(),
                        val: d(v),
                        label: format!("Edge policy {value}"),
                    });
                }
                w.push(RegWrite {
                    hive: "HKLM".into(),
                    key: edge.into(),
                    value: "HardwareAccelerationModeEnabled".into(),
                    val: hardware_accel.clone(),
                    label: "Edge policy HardwareAccelerationModeEnabled".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM".into(),
                    key: edge.into(),
                    value: "BatterySaverModeAvailability".into(),
                    val: d(if max { 0 } else { 1 }),
                    label: "Edge battery saver availability".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM".into(),
                    key: edge.into(),
                    value: "EfficiencyModeEnabled".into(),
                    val: None,
                    label: "Edge old efficiency policy removed".into(),
                });
                w.push(RegWrite {
                    hive: "HKLM".into(),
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
    _mode: Mode,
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
                    hive: hive_name.into(),
                    key: approved.into(),
                    value: app.into(),
                    val: if enable { None } else { Some(off.clone()) },
                    label: format!("Startup {}: {app}", if enable { "ON" } else { "OFF" }),
                };
                match w.iter_mut().find(|x| {
                    x.hive == write.hive
                        && x.key == write.key
                        && x.value.eq_ignore_ascii_case(&write.value)
                }) {
                    Some(existing) => *existing = write,
                    None => w.push(write),
                }
            }
        }
    };
    for app in &cfg.useful_startup_apps {
        handle(app, true); // useful = user said needed: never disabled for a mode
    }
    for app in &cfg.junk_startup_apps {
        handle(app, false);
    }
    w
}

/// Compare intended registry writes against what is actually stored.
/// `read(hive, key, value)` distinguishes absent (Ok(None)) from a read
/// error (Err(code)): an unreadable value is drift to report, never a
/// match for a delete-intended write. Two Windows quirks are honoured
/// without skipping the check: GpuPreference=0 is not persisted (absent
/// means 0, but a stored 1/2 is real drift), and a StartupApproved blob
/// is judged by its status byte (2 = enabled, 3 = disabled; the rest
/// is a timestamp Windows may rewrite), so a missing blob under a
/// disabled startup app is drift, not a pass.
/// Registry reader for drift: Ok(None) is absent, Err(code) is a
/// read failure, and the two are never conflated.
pub type RegReader<'a> = &'a dyn Fn(&str, &str, &str) -> Result<Option<RegVal>, u32>;

pub fn registry_drift(writes: &[RegWrite], read: RegReader<'_>) -> Vec<String> {
    let mut out = Vec::new();
    for w in writes {
        let actual = match read(&w.hive, &w.key, &w.value) {
            Ok(actual) => actual,
            Err(code) => {
                out.push(format!(
                    "Drift: {} ({} {}) could not be read (error {code})",
                    w.label, w.hive, w.key
                ));
                continue;
            }
        };
        let matches = if w.key.contains("StartupApproved") {
            match (&w.val, &actual) {
                // Intended enabled (blob deleted): absent, or an
                // enabled blob Windows kept, both mean enabled.
                (None, None) => true,
                (None, Some(RegVal::Binary(bytes))) => bytes.first() == Some(&2),
                // Intended disabled: only a disabled blob proves it;
                // absent means Windows defaults the app to enabled.
                (Some(RegVal::Binary(_)), Some(RegVal::Binary(bytes))) => bytes.first() == Some(&3),
                _ => false,
            }
        } else if w.key.eq_ignore_ascii_case(GPU_PREF_KEY)
            && w.value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE)
        {
            // Only the flag this app sets is judged; sibling flags
            // (Auto HDR, VRR) are the user's and may change freely.
            let token = |v: &Option<RegVal>| match v {
                Some(RegVal::Str(text)) | Some(RegVal::ExpandStr(text)) => {
                    parse_semicolon_token(text, "SwapEffectUpgradeEnable")
                }
                _ => None,
            };
            token(&actual) == token(&w.val)
        } else if w.key.eq_ignore_ascii_case(GPU_PREF_KEY) {
            // Judge only the GpuPreference token: sibling tokens
            // (Auto HDR, flip model, specific adapter) preserved by
            // the merged write must not read as drift forever, and
            // preference 0 may be stored as absent.
            match &w.val {
                Some(RegVal::Str(text)) | Some(RegVal::ExpandStr(text)) => {
                    match parse_gpu_pref_value(text) {
                        Some(0) => match &actual {
                            None => true,
                            Some(RegVal::Str(a)) | Some(RegVal::ExpandStr(a)) => {
                                parse_gpu_pref_value(a).is_none_or(|v| v == 0)
                            }
                            _ => false,
                        },
                        Some(pref) => match &actual {
                            Some(RegVal::Str(a)) | Some(RegVal::ExpandStr(a)) => {
                                parse_gpu_pref_value(a) == Some(pref)
                            }
                            _ => false,
                        },
                        None => actual == w.val,
                    }
                }
                _ => actual == w.val,
            }
        } else {
            actual == w.val
        };
        if !matches {
            out.push(format!(
                "Drift: {} ({} {}) does not match the mode",
                w.label, w.hive, w.key
            ));
        }
    }
    out
}

/// Largest overlay snapshot this app can legitimately write: every
/// processor row mirrored into both Windows 11 overlays. Derived
/// from the table itself, so growing the table can never make the
/// snapshot validator reject the app's own backup.
pub fn overlay_snapshot_cap() -> usize {
    2 * power_settings(Mode::Maximum, &Config::default())
        .iter()
        .filter(|s| s.subgroup == SUB_PROCESSOR)
        .count()
}

/// Rows that may legitimately be absent on a given machine: core-class
/// copies, optional hardware subgroups, and settings only some systems
/// expose. One shared answer for drift, current-mode detection, apply
/// write/verify and the overlay mirror, so an absent optional row is
/// skipped everywhere and never reported as drift, Mixed, or an apply
/// error that re-applying cannot fix.
pub fn optional_absent(s: &PowerSetting) -> bool {
    s.class1
        || s.class2
        || matches!(
            s.subgroup,
            SUB_WIFI | SUB_USB | SUB_PCIE | SUB_ENERGYSAVER | SUB_MULTIMEDIA | SUB_DESKTOP
        )
        || s.setting == "94ac6d29-73ce-41a6-809f-6363ba21b47e"
        || s.setting == "96996bc0-ad50-47ec-923b-6f41874dd9eb"
        || s.setting == "99ff10e7-23b1-4c07-a9d1-5c3206d741b4"
        || s.setting == "fbd9aa66-9553-4097-ba44-ed6e9d65eab8"
        || s.setting == "8ec4b3a5-6868-48c2-be75-4f3044be88a7"
        || s.setting == "0b2d69d7-a2a1-449c-9680-f91c70521c60"
        || s.setting == "25dfa149-5dd1-4736-b5ab-e8a37b5b8187"
        || s.setting == "0e796bdb-100d-47d6-a2d5-f7d2daa51f51"
        || s.setting == "abfc2519-3608-4c2a-94ea-171b0ed546ab"
        || s.setting == "90959d22-d6a1-49b9-af93-bce885ad335b"
        || s.setting == "a9ceb8da-cd46-44fb-a98b-02af69de4623"
        || s.setting == "a4b195f5-8225-47d8-8012-9d41369786e2"
        || s.setting == "d639518a-e56d-4345-8af2-b9f32fb26109"
        || s.setting == "d3d55efd-c1ff-424e-9dc3-441be7833010"
        || s.setting == "fc95af4d-40e7-4b6d-835a-56d131dbc80e"
        || s.setting == "dbc9e238-6de9-49e3-92cd-8c2b4946b472"
        || s.setting == "fc7372b6-ab2d-43ee-8797-15e9841f2cca"
        || s.setting == "97cfac41-2217-47eb-992d-618b1977c907"
        || s.setting == "8baa4a8a-14c6-4451-8e8b-14bdbd197537"
        || s.setting == "06cadf0e-64ed-448a-8927-ce7bf90eb35d"
        || s.setting == "12a0ab44-fe28-4fa9-b3bd-4b64f44960a6"
        || s.setting == "465e1f50-b610-473a-ab58-00d1077dc418"
        || s.setting == "40fbefc7-2e9d-4d25-a185-0cfd8574bac6"
        || s.setting == "4d2b0152-7d5c-498b-88e2-34345392a2c5"
        || s.setting == "984cf492-3bed-4488-a8f9-4286c97bf5aa"
        || s.setting == "d8edeb9b-95cf-4f95-a73c-b061973693c8"
        || s.setting == "7b224883-b3cc-4d79-819f-8374152cbe7c"
        || s.setting == "4b92d758-5a24-4851-a470-815d78aee119"
        || s.setting == "2ddd5a84-5a71-437e-912a-db0b8c788732"
        || s.setting == "dfd10d17-d5eb-45dd-877a-9a34ddd15c82"
        || s.setting == "943c8cb6-6f93-4227-ad87-e9a3feec08d1"
        || s.setting == "c7be0679-2817-4d69-9d02-519a537ed0c6"
        || s.setting == "71021b41-c749-4d21-be74-a00f335d582b"
        || s.setting == "bae08b81-2d5e-4688-ad6a-13243356654b"
        || s.setting == "619b7505-003b-4e82-b7a6-4dd29c300971"
        || s.setting == "c4581c31-89ab-4597-8e2b-9c9cab440e6b"
        || s.setting == "4b70f900-cdd9-4e66-aa26-ae8417f98173"
        || s.setting == "4e4450b3-6179-4e91-b8f1-5bb9938f81a1"
        || s.setting == "4faab71a-92e5-4726-b531-224559672d19"
        || s.setting == "dab60367-53fe-4fbc-825e-521d069d2456"
        || s.setting == "cfeda3d0-7697-4566-a922-a9086cd49dfa"
        || s.setting == "6c2993b0-8f48-481f-bcc6-00dd2742aa06"
        || s.setting == "3b04d4fd-1cc7-4f23-ab1c-d1337819c4bb"
        || s.setting == "f735a673-2066-4f80-a0c5-ddee0cf1bf5d"
        || s.setting == "2430ab6f-a520-44a2-9601-f7f23b5134b1"
        || s.setting == "4bdaf4e9-d103-46d7-a5f0-6280121616ef"
        || s.setting == "616cdaa5-695e-4545-97ad-97dc2d1bdd88"
        || s.setting == "9943e905-9a30-4ec1-9b99-44dd3b76f7a2"
        || s.setting == "447235c7-6a8d-4cc0-8e24-9eaf70b96e2b"
        || s.setting == "b28a6829-c5f7-444e-8f61-10e24e85c532"
        || s.setting == "7d24baa7-0b84-480f-840c-1b0743c00f5f"
        || s.setting == "b0deaf6b-59c0-4523-8a45-ca7f40244114"
        || s.setting == "b669a5e9-7b1d-4132-baaa-49190abcfeb6"
        || s.setting == "2bfc24f9-5ea2-4801-8213-3dbae01aa39d"
        || s.setting == "e0007330-f589-42ed-a401-5ddb10e785d3"
        || s.setting == "5ba7419a-295c-4b02-841b-66799388d6da"
        || s.setting == "fddc842b-8364-4edc-94cf-c17f60de1c80"
        || s.setting == "60fbe21b-efd9-49f2-b066-8674d8e9f423"
        || s.setting == "6ece9e1f-b6dd-42bf-b1b7-5a512b10c092"
        || s.setting == "12fd031f-53d2-4bf4-ac6d-c699fc9538c7"
        || s.setting == "69439b22-221b-4830-bd34-f7bcece24583"
        || s.setting == "6788488b-1b90-4d11-8fa7-973e470dff47"
        || s.setting == "43f278bc-0f8a-46d0-8b31-9a23e615d713"
        || s.setting == "bf903d33-9d24-49d3-a468-e65e0325046a"
        || s.setting == "53824d46-87bd-4739-aa1b-aa793fac36d6"
        || s.setting == "828423eb-8662-4344-90f7-52bf15870f5a"
        || s.setting == "1a98ad09-af22-42ca-8e61-f0a5802c270a"
        || s.setting == "603fe9ce-8d01-4b48-a968-1d706c28fd5c"
        || s.setting == "3619c3f2-afb2-4afc-b0e9-e7fef372de36"
        || s.setting == "d4c1d4c8-d5cc-43d3-b83e-fc51215cb04d"
        || s.setting == "833a6b62-dfa4-46d1-82f8-e09e34d029d6"
        || s.setting == "a7066653-8d6c-40a8-910e-a1f54b84c7e5"
        || s.setting == "80e3c60e-bb94-4ad8-bbe0-0d3195efc663"
        || s.setting == "684c3e69-a4f7-4014-8754-d45179a56167"
        || s.setting == "cf8c6097-12b8-4279-bbdd-44601ee5209d"
        || s.setting == "ee16691e-6ab3-4619-bb48-1c77c9357e5a"
        || s.setting == "a79c8e0e-f271-482d-8f8a-5db9a18312de"
        || s.setting == "0a7d6ab6-ac83-4ad1-8282-eca5b58308f3"
        || s.setting == "3166bc41-7e98-4e03-b34e-ec0f5f2b218e"
        || s.setting == "51dea550-bb38-4bc4-991b-eacf37be5ec8"
        || s.setting == "68afb2d9-ee95-47a8-8f50-4115088073b1"
        || s.setting == "245d8541-3943-4422-b025-13a784f679b7"
        || s.setting == "c36f0eb4-2988-4a70-8eee-0884fc2c2433"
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
                } else if optional_absent(&s) {
                    // Optional row this machine may not have: skipped
                    // with a reason, never permanent drift.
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

/// One app the user added for a per-app GPU preference: the exact
/// exe path (Windows keys the preference by path, so a launcher and
/// the program it starts are different entries) and the choice:
/// 0 Smart, 1 Discrete, 2 Integrated, 3 Default (let Windows decide).
/// Smart resolves at apply time like the browser choice, because
/// Windows has no AC/DC form for this preference.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuApp {
    pub path: String,
    pub preference: u32,
}

impl GpuApp {
    /// Display name from the file name, extension dropped.
    pub fn display_name(&self) -> String {
        let file = self
            .path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&self.path)
            .trim();
        let stem = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"));
        let name = stem.unwrap_or(file);
        if name.is_empty() {
            "App".to_string()
        } else {
            name.to_string()
        }
    }
}

/// Resolve one added app's choice to the Windows GpuPreference value
/// (0 default, 1 power saving/integrated, 2 high performance/
/// discrete), or None when this machine has no discrete GPU beside
/// another adapter: then there is nothing to choose and nothing is
/// written. Microsoft documents the preference as a request the app
/// may override, read at launch, so a running app keeps its GPU
/// until restarted. Smart mirrors the browser rule: discrete only
/// in Maximum plugged in, integrated on battery so the discrete GPU
/// can sleep, system default in Efficient plugged in. Discrete and
/// Integrated are the user's explicit word in both modes; without a
/// true hybrid pair Integrated falls back to the system default,
/// never a fake pin.
pub fn app_gpu_pref(
    choice: u32,
    mode: Mode,
    on_ac: Option<bool>,
    hybrid: bool,
    has_discrete: bool,
) -> Option<u32> {
    if !has_discrete {
        return None;
    }
    let integrated = if hybrid { 1 } else { 0 };
    Some(match choice {
        1 => 2,
        2 => integrated,
        3 => 0,
        _ => match (mode, on_ac) {
            (Mode::Maximum, Some(false)) => integrated,
            (Mode::Maximum, _) => 2,
            (Mode::Efficient, Some(false)) => integrated,
            (Mode::Efficient, _) => 0,
        },
    })
}

/// Normalize a Windows exe path for comparison and registry use:
/// quotes and forward slashes from a paste or picker, duplicate
/// separators and a trailing separator never create a second,
/// non-matching preference entry. Case is preserved (the registry
/// value name keeps it); comparisons fold case separately.
pub fn normalize_windows_path(path: &str) -> String {
    let p = path.trim().trim_matches('"').trim().replace('/', "\\");
    let mut out = String::with_capacity(p.len());
    let mut prev_sep = false;
    for ch in p.chars() {
        if ch == '\\' {
            if prev_sep && out.len() > 2 {
                continue;
            }
            prev_sep = true;
        } else {
            prev_sep = false;
        }
        out.push(ch);
    }
    while out.len() > 3 && out.ends_with('\\') {
        out.pop();
    }
    out
}

fn path_parts(path: &str) -> Vec<String> {
    normalize_windows_path(path)
        .split('\\')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn version_key(folder: &str) -> Option<Vec<u64>> {
    let rest = folder
        .to_ascii_lowercase()
        .strip_prefix("app-")?
        .to_string();
    let nums: Vec<u64> = rest
        .split(['.', '-', '_'])
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.is_empty() {
        None
    } else {
        Some(nums)
    }
}

/// Resolve a Squirrel-style install to the real, newest program exe.
/// Discord and friends install as `<root>\Update.exe` plus
/// `<root>\app-<version>\<App>.exe`; the shortcut and the file a
/// user picks are often Update.exe, but Windows keys the GPU
/// preference by the running program's exact path, so a preference
/// on Update.exe (or on last version's folder after an update)
/// never reaches the app. Given any of those paths, return the
/// newest sibling version's matching exe. None when the path is
/// not Squirrel-shaped or no newer matching exe exists.
pub fn squirrel_resolve(
    path: &str,
    exists: &dyn Fn(&str) -> bool,
    list_dir: &dyn Fn(&str) -> Vec<String>,
) -> Option<String> {
    let norm = normalize_windows_path(path);
    let parts = path_parts(&norm);
    if parts.len() < 2 {
        return None;
    }
    let file = parts.last()?.clone();
    let file_l = file.to_ascii_lowercase();
    // Root = folder holding Update.exe / the app-* folders.
    let (root_parts, wanted): (Vec<String>, Option<String>) =
        if file_l == "update.exe" || file_l == "squirrel.exe" {
            (parts[..parts.len() - 1].to_vec(), None)
        } else if parts.len() >= 3 && version_key(&parts[parts.len() - 2]).is_some() {
            (parts[..parts.len() - 2].to_vec(), Some(file.clone()))
        } else {
            return None;
        };
    let root = root_parts.join("\\");
    let root = if root.len() == 2 && root.ends_with(':') {
        format!("{root}\\")
    } else {
        root
    };
    let mut versions: Vec<(Vec<u64>, String)> = list_dir(&root)
        .into_iter()
        .filter_map(|name| version_key(&name).map(|k| (k, name)))
        .collect();
    versions.sort();
    let (_, newest) = versions.last()?;
    let dir = format!("{}\\{}", root.trim_end_matches('\\'), newest);
    // Which exe inside? The one named like the install folder
    // (Discord -> Discord.exe), else the wanted name, else the
    // only non-updater exe present.
    let root_name = root_parts.last().cloned().unwrap_or_default();
    let mut candidates: Vec<String> = Vec::new();
    if let Some(w) = &wanted {
        candidates.push(w.clone());
    }
    candidates.push(format!("{root_name}.exe"));
    for cand in &candidates {
        let full = format!("{dir}\\{cand}");
        if exists(&full) {
            return Some(full);
        }
    }
    let exes: Vec<String> = list_dir(&dir)
        .into_iter()
        .filter(|n| {
            let l = n.to_ascii_lowercase();
            l.ends_with(".exe") && l != "update.exe" && l != "squirrel.exe"
        })
        .collect();
    if exes.len() == 1 {
        let full = format!("{dir}\\{}", exes[0]);
        if exists(&full) {
            return Some(full);
        }
    }
    None
}

/// Identity keys for one added app, so a category default for the
/// same program under a different path spelling (Update.exe, an
/// older app-* folder, different case) can never overwrite the
/// user's explicit choice for the real exe.
pub fn gpu_app_claim_keys(path: &str) -> Vec<String> {
    let norm = normalize_windows_path(path).to_ascii_lowercase();
    let mut keys = vec![norm.clone()];
    let parts = path_parts(path);
    if parts.len() >= 2 {
        let file = parts.last().unwrap().to_ascii_lowercase();
        if file == "update.exe" || file == "squirrel.exe" {
            let root = parts[..parts.len() - 1].join("\\").to_ascii_lowercase();
            keys.push(format!("squirrel:{root}"));
        } else if parts.len() >= 3 && version_key(&parts[parts.len() - 2]).is_some() {
            let root = parts[..parts.len() - 2].join("\\").to_ascii_lowercase();
            keys.push(format!("squirrel:{root}"));
            keys.push(format!("squirrel:{root}|{file}"));
        }
    }
    keys
}

/// Parse a stored GpuPreference value ("GpuPreference=2;"), possibly
/// beside sibling tokens Windows or another tool added.
pub fn parse_gpu_pref_value(value: &str) -> Option<u32> {
    for token in value.split(';') {
        let token = token.trim();
        if let Some(rest) = token
            .to_ascii_lowercase()
            .strip_prefix("gpupreference=")
            .map(str::to_string)
        {
            return rest.trim().parse::<u32>().ok().filter(|v| *v <= 2);
        }
    }
    None
}

/// Human label for a resolved preference value.
pub fn gpu_pref_label(pref: u32) -> &'static str {
    match pref {
        2 => "Discrete",
        1 => "Integrated",
        _ => "System default",
    }
}

/// Merge a GpuPreference into the stored per-app string, preserving
/// every sibling token (AutoHDREnable, SwapEffectUpgradeEnable,
/// SpecificAdapter, anything newer Windows adds) exactly and in
/// order. Overwriting the whole string — the old behaviour — erased
/// the user's per-app Auto HDR / windowed-games choices in Windows
/// Settings and any specific-adapter pin, so a "successful" write
/// silently undid other settings. Only the GpuPreference token is
/// set; duplicates collapse to the single set value.
pub fn merge_gpu_pref_value(current: Option<&str>, pref: u32) -> String {
    let mut out = String::new();
    let mut set = false;
    for token in current.unwrap_or("").split(';') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let key = token.split('=').next().unwrap_or("").trim();
        if key.eq_ignore_ascii_case("GpuPreference") {
            if !set {
                out.push_str(&format!("GpuPreference={pref};"));
                set = true;
            }
        } else {
            out.push_str(token);
            out.push(';');
        }
    }
    if !set {
        out.push_str(&format!("GpuPreference={pref};"));
    }
    out
}

/// One `Key=Value` token from a semicolon registry string.
pub fn parse_semicolon_token(value: &str, key: &str) -> Option<String> {
    value.split(';').find_map(|token| {
        let (k, v) = token.trim().split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case(key)
            .then(|| v.trim().to_string())
    })
}

/// Remove only the GpuPreference token, preserving sibling tokens
/// exactly. None when nothing remains (delete the value).
pub fn strip_gpu_pref_value(current: Option<&str>) -> Option<String> {
    let mut out = String::new();
    for token in current.unwrap_or("").split(';') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let key = token.split('=').next().unwrap_or("").trim();
        if !key.eq_ignore_ascii_case("GpuPreference") {
            out.push_str(token);
            out.push(';');
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Expand per-app GPU preference writes to every target hive, so
/// snapshot, write, readback, drift and rollback all cover the
/// signed-in user's HKU hive exactly like HKCU. The global DirectX
/// string stays HKCU-only (it is the process user's own setting).
pub fn expand_gpu_pref_writes(writes: Vec<RegWrite>, hives: &[String]) -> Vec<RegWrite> {
    let mut out = Vec::with_capacity(writes.len());
    for w in writes {
        if w.key.eq_ignore_ascii_case(GPU_PREF_KEY)
            && !w.value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE)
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

/// What a snapshot should record as the pre-AetherMode GPU value.
/// The captured original stands while the stored value is still the
/// one this app last wrote; if the user changed it since (stored
/// differs from last written), their newer value is the original
/// now, never the stale capture.
pub fn gpu_original_to_snapshot(
    original: Option<&str>,
    last_written: Option<&str>,
    current: Option<&str>,
) -> Option<String> {
    match last_written {
        Some(written) if current != Some(written) => current.map(str::to_string),
        _ => original.map(str::to_string),
    }
}

/// Which registry hives a per-app GPU preference must land in.
/// HKCU is the process token's user. When the app runs elevated as
/// a DIFFERENT admin than the signed-in user, HKCU is that admin's
/// hive and the preference never reaches the apps the signed-in
/// user launches — a silent "still nothing". Then the interactive
/// user's hive under HKEY_USERS\<SID> must be written too (the
/// signed-in user's copy is the one Windows reads for their apps).
/// Same user (the common elevate-own-account case): HKCU only.
pub fn gpu_pref_hives(current_sid: Option<&str>, interactive_sid: Option<&str>) -> Vec<String> {
    let mut hives = vec!["HKCU".to_string()];
    if let (Some(cur), Some(inter)) = (current_sid, interactive_sid) {
        if !cur.eq_ignore_ascii_case(inter) && is_plausible_sid(inter) {
            hives.push(format!("HKU\\{inter}"));
        }
    }
    hives
}

/// A SID string safe to splice into a registry path: S-1- followed
/// by digits and dashes only, bounded length. Anything else is not
/// a SID this app will write under.
pub fn is_plausible_sid(sid: &str) -> bool {
    sid.len() >= 8
        && sid.len() <= 184
        && sid.starts_with("S-1-")
        && sid[4..].chars().all(|c| c.is_ascii_digit() || c == '-')
        && !sid.ends_with('-')
}

/// Which adapter a running app's GPU work is on, from passive PDH
/// GPU Engine instances (pid_N_luid_0xHI_0xLO_phys_0_eng_N_engtype_X).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppGpuVerdict {
    Discrete,
    Integrated,
    Both,
    /// Running, but no GPU engine instance for its processes:
    /// idle, software rendering, or hardware acceleration off
    /// inside the app. Never guessed into an adapter.
    NoGpuWork,
    /// Display-adapter set unknown, so instances cannot be named.
    Unknown,
    NotRunning,
}

impl AppGpuVerdict {
    pub fn label(self) -> &'static str {
        match self {
            AppGpuVerdict::Discrete => "Discrete",
            AppGpuVerdict::Integrated => "Integrated",
            AppGpuVerdict::Both => "Both GPUs",
            AppGpuVerdict::NoGpuWork => "no GPU work seen (idle or hardware acceleration off)",
            AppGpuVerdict::Unknown => "unknown",
            AppGpuVerdict::NotRunning => "not running",
        }
    }
}

/// Parse (pid, adapter LUID) from one GPU Engine instance name.
pub fn parse_gpu_engine_instance(name: &str) -> Option<(u32, (i32, u32))> {
    let lower = name.to_ascii_lowercase();
    let pid: u32 = lower
        .strip_prefix("pid_")?
        .split('_')
        .next()?
        .parse()
        .ok()?;
    let rest = lower.split("luid_").nth(1)?;
    let mut parts = rest.split('_');
    let hi = parts.next()?.strip_prefix("0x")?;
    let lo = parts.next()?.strip_prefix("0x")?;
    Some((
        pid,
        (
            i32::from_str_radix(hi, 16).ok()?,
            u32::from_str_radix(lo, 16).ok()?,
        ),
    ))
}

/// Verdict for one app from its PIDs and the GPU Engine instances.
/// `discrete_drives_display` names the display LUIDs: on a classic
/// hybrid the integrated GPU drives the panel, so display LUID =
/// integrated and any other LUID = discrete; with a mux the roles
/// swap. None = roles unknown, verdict stays Unknown. Only
/// instances with real utilisation count: a zero instance is an
/// engine that exists, not work on that adapter (Chromium keeps a
/// compositing engine on the display adapter even when rendering
/// discrete, so Both is an honest, common answer).
pub fn app_gpu_verdict(
    pids: &[u32],
    instances: &[(String, f64)],
    display_luids: Option<&[(i32, u32)]>,
    discrete_drives_display: Option<bool>,
) -> AppGpuVerdict {
    if pids.is_empty() {
        return AppGpuVerdict::NotRunning;
    }
    let (Some(display), Some(discrete_is_display)) = (display_luids, discrete_drives_display)
    else {
        return AppGpuVerdict::Unknown;
    };
    let (mut on_discrete, mut on_integrated) = (false, false);
    for (name, value) in instances {
        if !value.is_finite() || *value <= 0.05 {
            continue;
        }
        let Some((pid, luid)) = parse_gpu_engine_instance(name) else {
            continue;
        };
        if !pids.contains(&pid) {
            continue;
        }
        let is_display = display.contains(&luid);
        if is_display == discrete_is_display {
            on_discrete = true;
        } else {
            on_integrated = true;
        }
    }
    match (on_discrete, on_integrated) {
        (true, true) => AppGpuVerdict::Both,
        (true, false) => AppGpuVerdict::Discrete,
        (false, true) => AppGpuVerdict::Integrated,
        (false, false) => AppGpuVerdict::NoGpuWork,
    }
}

/// Chromium/Electron launch switch that forces the discrete GPU,
/// for apps launched from here. The registry preference is a
/// request Chromium may not honour for its GPU process; the switch
/// is Chromium's own. Only ever passed to an app proven Electron
/// (resources\app.asar beside the exe) or a known Chromium browser
/// exe name — an unknown program must never receive foreign args.
pub fn chromium_gpu_switch(exe_name: &str, is_electron: bool, pref: u32) -> Option<&'static str> {
    let name = exe_name.to_ascii_lowercase();
    let chromium = is_electron
        || matches!(
            name.as_str(),
            "chrome.exe"
                | "brave.exe"
                | "msedge.exe"
                | "opera.exe"
                | "opera_gx.exe"
                | "vivaldi.exe"
                | "arc.exe"
        );
    if !chromium {
        return None;
    }
    match pref {
        2 => Some("--force-high-performance-gpu"),
        1 => Some("--force-low-power-gpu"),
        _ => None,
    }
}

/// User-editable rules. Lives in the config file beside the exe.
/// Every field is range-validated; unsafe values are never applied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Maximum brightness plugged in.
    pub maximum_brightness: u32,
    /// Maximum brightness on battery. Default 80: bounded where the
    /// panel drains most, until the user chooses otherwise.
    pub maximum_brightness_battery: u32,
    /// Efficient brightness plugged in. Default 60: readable at a desk
    /// without paying full brightness for it.
    pub efficient_brightness_plugged: u32,
    /// Efficient brightness on battery.
    pub efficient_brightness: u32,
    /// 0 = use detected panel maximum.
    pub maximum_refresh_hz: u32,
    pub efficient_refresh_hz: u32,
    /// Efficient sleep timer on battery.
    pub efficient_standby_minutes: u32,
    /// Efficient screen-off timer on battery.
    pub efficient_monitor_minutes: u32,
    /// Efficient sleep timer plugged in. Default 30: the old derived
    /// plugged-in value at the default battery timer, now chosen
    /// directly. Never is not offered: Efficient always sleeps.
    pub efficient_standby_plugged_minutes: u32,
    /// Efficient screen-off timer plugged in. Default 10, likewise.
    pub efficient_monitor_plugged_minutes: u32,
    /// Maximum plugged-in timers. 0 = never, the default, so Maximum
    /// keeps the screen on and never sleeps unless the user opts in.
    /// Battery guardrails are fixed and never follow these values.
    pub maximum_standby_minutes: u32,
    pub maximum_monitor_minutes: u32,
    /// Maximum timers on battery, inside the old fixed guardrail:
    /// sleep 5-30 minutes, screen 1-10, defaults the old 30 and 10.
    /// They can only end idle time sooner, never later, and never
    /// is not offered, so even Maximum always sleeps on battery.
    pub maximum_standby_battery_minutes: u32,
    pub maximum_monitor_battery_minutes: u32,
    /// Battery level where Efficient turns Energy Saver on, on battery
    /// only. Default 50 (half charge). Clamped to the 10-50% preset
    /// range Windows itself offers, between Never and Always: Efficient
    /// never gives up the low-battery saving, and never runs the saver
    /// from a full charge. The Maximum 20% guard is fixed, not a setting.
    pub efficient_energy_saver_percent: u32,
    /// Battery level where Maximum turns Energy Saver on, on battery
    /// only. Default 20, the old fixed guard. Clamped to 10-30%, the
    /// late end of the preset range Windows itself offers: Never is
    /// not offered, so Maximum always keeps a last-charge saving, and
    /// 30% caps it so Maximum never starts saving with plenty of
    /// charge left. A worn battery earns the earlier end.
    pub maximum_energy_saver_percent: u32,
    /// Battery level where the low-battery warning appears, same in
    /// both modes. Default 10, the old fixed level. Clamped to
    /// 10-30%: it can only warn earlier than before, never later, and
    /// the reserve 7% / critical 5% hibernate ladder below it is
    /// fixed. A worn or fast-draining battery earns the earlier end.
    pub low_battery_warning_percent: u32,
    /// Idle dim brightness in Efficient on battery, an absolute
    /// percentage as Windows stores it. Default 40, the old fixed
    /// level. Clamped to 20-60%: never near-black, where alerts hide
    /// and little more is saved, and never so high the dim saves
    /// nothing. The table also caps it below the chosen Efficient
    /// battery brightness, so it can never brighten an idle screen.
    pub efficient_dimmed_brightness_percent: u32,
    /// Browser GPU choice: 0 Smart (discrete in Maximum plugged in,
    /// integrated on battery, system default in Efficient plugged
    /// in), 1 discrete in Maximum on both sources, 2 integrated
    /// always. Resolved at apply time; see browser_gpu_pref.
    pub browser_gpu_preference: u32,
    /// Force browser hardware acceleration on in both modes. Default
    /// on: software rendering burns CPU. Off removes the policy and
    /// returns the choice to the browser, for a driver that breaks
    /// with acceleration on.
    pub browser_hardware_acceleration: bool,
    /// Efficient Memory Saver level: 0 moderate, 1 balanced
    /// (default), 2 maximum savings. Maximum mode turns Memory
    /// Saver off regardless.
    pub efficient_memory_saver_level: u32,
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
    /// Legacy name-only list, kept working; new apps go in gpu_apps.
    pub high_performance_gpu_apps: Vec<String>,
    /// Apps the user added by exact exe path for a per-app GPU
    /// preference (Smart / Discrete / Integrated / Default). Empty by
    /// default: nothing is guessed for the user.
    pub gpu_apps: Vec<GpuApp>,
    /// Settings this version does not know, preserved exactly as written so
    /// saving from an older build never deletes a newer build's settings.
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            maximum_brightness: 100,
            maximum_brightness_battery: 80,
            efficient_brightness_plugged: 60,
            efficient_brightness: 45,
            maximum_refresh_hz: 0,
            efficient_refresh_hz: 0,
            efficient_standby_minutes: 15,
            efficient_monitor_minutes: 5,
            efficient_standby_plugged_minutes: 30,
            efficient_monitor_plugged_minutes: 10,
            maximum_standby_minutes: 0,
            maximum_monitor_minutes: 0,
            maximum_standby_battery_minutes: 30,
            maximum_monitor_battery_minutes: 10,
            efficient_energy_saver_percent: 50,
            maximum_energy_saver_percent: 20,
            low_battery_warning_percent: 10,
            efficient_dimmed_brightness_percent: 40,
            browser_gpu_preference: 0,
            browser_hardware_acceleration: true,
            efficient_memory_saver_level: 1,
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
            gpu_apps: Vec::new(),
            extra: toml::Table::new(),
        }
    }
}

/// One-click starting points for the numeric Settings values.
///
/// A preset is only a stored set of the brightness, refresh, timer,
/// Energy Saver levels, low-battery warning and idle dim values. It never touches the app lists, the policy
/// switches, the update switch or vendor guidance, and it does not apply
/// a mode or save by itself: the values land in Settings, where they can
/// be reviewed, tweaked, saved or reverted like any other edit. Tweaking
/// a value afterwards makes the set Custom, so the name never claims
/// values the sliders no longer show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPreset {
    Everyday,
    Desk,
    Travel,
    Quiet,
    Present,
}

impl SettingsPreset {
    pub const ALL: [SettingsPreset; 5] = [
        SettingsPreset::Everyday,
        SettingsPreset::Desk,
        SettingsPreset::Travel,
        SettingsPreset::Quiet,
        SettingsPreset::Present,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsPreset::Everyday => "Everyday",
            SettingsPreset::Desk => "Desk",
            SettingsPreset::Travel => "Travel",
            SettingsPreset::Quiet => "Quiet",
            SettingsPreset::Present => "Present",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            SettingsPreset::Everyday => "The safe defaults.",
            SettingsPreset::Desk => "Brighter Efficient, longer plugged-in timers.",
            SettingsPreset::Travel => "Dimmer on battery, short timers, early warnings.",
            SettingsPreset::Quiet => "Low brightness and short timers for night use.",
            SettingsPreset::Present => "Bright, screen stays on plugged in, battery still guarded.",
        }
    }

    /// (brightness Maximum AC/DC, Efficient AC/DC, refresh Maximum /
    /// Efficient, timers Maximum plugged-in sleep/screen, Maximum
    /// battery sleep/screen, Efficient plugged-in sleep/screen,
    /// Efficient battery sleep/screen, Efficient and Maximum Energy
    /// Saver levels, low-battery warning level, Efficient idle dim
    /// level on battery). Every value
    /// stays inside the ranges
    /// `Config::validate` allows, battery brightness never exceeds
    /// plugged-in, and screen-off never exceeds its sleep timer.
    fn values(self) -> ([u32; 4], [u32; 2], [u32; 8], u32, u32, u32, u32) {
        match self {
            SettingsPreset::Everyday => (
                [100, 80, 60, 45],
                [0, 0],
                [0, 0, 30, 10, 30, 10, 15, 5],
                50,
                20,
                10,
                40,
            ),
            SettingsPreset::Desk => (
                [100, 80, 70, 50],
                [0, 0],
                [60, 15, 30, 10, 30, 10, 30, 10],
                30,
                20,
                10,
                40,
            ),
            SettingsPreset::Travel => (
                [90, 60, 50, 35],
                [0, 0],
                [30, 10, 15, 5, 30, 10, 10, 3],
                50,
                30,
                20,
                25,
            ),
            SettingsPreset::Quiet => (
                [80, 50, 40, 30],
                [0, 0],
                [20, 5, 20, 5, 30, 10, 10, 3],
                40,
                20,
                15,
                20,
            ),
            // Presenting: bright and the screen stays on while plugged
            // in (Maximum never, Efficient a long bounded pair), but
            // battery keeps every guardrail — Maximum battery timers
            // stay at the 30/10 ceiling, Efficient battery timers only
            // stretch to 30/15, Energy Saver still starts, and the
            // low-battery warning moves earlier so there is time to
            // plug in mid-talk. Never indefinite on battery.
            SettingsPreset::Present => (
                [100, 90, 80, 70],
                [0, 0],
                [0, 0, 30, 10, 120, 60, 30, 15],
                30,
                20,
                15,
                50,
            ),
        }
    }

    pub fn apply_to(self, cfg: &mut Config) {
        let (bright, refresh, timers, energy_saver, maximum_energy_saver, low_battery, dimmed) =
            self.values();
        cfg.maximum_brightness = bright[0];
        cfg.maximum_brightness_battery = bright[1];
        cfg.efficient_brightness_plugged = bright[2];
        cfg.efficient_brightness = bright[3];
        cfg.maximum_refresh_hz = refresh[0];
        cfg.efficient_refresh_hz = refresh[1];
        cfg.maximum_standby_minutes = timers[0];
        cfg.maximum_monitor_minutes = timers[1];
        cfg.maximum_standby_battery_minutes = timers[2];
        cfg.maximum_monitor_battery_minutes = timers[3];
        cfg.efficient_standby_plugged_minutes = timers[4];
        cfg.efficient_monitor_plugged_minutes = timers[5];
        cfg.efficient_standby_minutes = timers[6];
        cfg.efficient_monitor_minutes = timers[7];
        cfg.efficient_energy_saver_percent = energy_saver;
        cfg.maximum_energy_saver_percent = maximum_energy_saver;
        cfg.low_battery_warning_percent = low_battery;
        cfg.efficient_dimmed_brightness_percent = dimmed;
    }

    /// The preset the current values match exactly, if any. Anything
    /// else is Custom: the name follows the sliders, never the reverse.
    pub fn matching(cfg: &Config) -> Option<SettingsPreset> {
        SettingsPreset::ALL.into_iter().find(|preset| {
            let mut probe = cfg.clone();
            preset.apply_to(&mut probe);
            &probe == cfg
        })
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
        clamp(
            "maximum_brightness_battery",
            &mut self.maximum_brightness_battery,
            10,
            100,
            &mut fixed,
        );
        clamp(
            "efficient_brightness_plugged",
            &mut self.efficient_brightness_plugged,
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
        // 0 means smart (highest rate up to 120 Hz); an explicit
        // rate, 60 included, is the user's word and is honored.
        if (1..24).contains(&self.efficient_refresh_hz) {
            fixed.push(format!(
                "efficient_refresh_hz={} is not a real panel rate, set to 0 (smart)",
                self.efficient_refresh_hz
            ));
            self.efficient_refresh_hz = 0;
        }
        clamp(
            "efficient_refresh_hz",
            &mut self.efficient_refresh_hz,
            0,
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
        // Plugged-in Efficient timers share the battery caps and the
        // no-never floor: Efficient always ends idle time in sleep.
        clamp(
            "efficient_standby_plugged_minutes",
            &mut self.efficient_standby_plugged_minutes,
            1,
            240,
            &mut fixed,
        );
        clamp(
            "efficient_monitor_plugged_minutes",
            &mut self.efficient_monitor_plugged_minutes,
            1,
            120,
            &mut fixed,
        );
        // 0 means never; the caps match the Efficient timer caps.
        clamp(
            "maximum_standby_minutes",
            &mut self.maximum_standby_minutes,
            0,
            240,
            &mut fixed,
        );
        clamp(
            "maximum_monitor_minutes",
            &mut self.maximum_monitor_minutes,
            0,
            120,
            &mut fixed,
        );
        // Battery Maximum timers live inside the old guardrail:
        // sooner is allowed, later or never is clamped back.
        clamp(
            "maximum_standby_battery_minutes",
            &mut self.maximum_standby_battery_minutes,
            5,
            30,
            &mut fixed,
        );
        clamp(
            "maximum_monitor_battery_minutes",
            &mut self.maximum_monitor_battery_minutes,
            1,
            10,
            &mut fixed,
        );
        // The Windows preset range: never Never (0) in Efficient, never
        // Always (100) either.
        clamp(
            "efficient_energy_saver_percent",
            &mut self.efficient_energy_saver_percent,
            10,
            50,
            &mut fixed,
        );
        // Earlier than 10% is never allowed: the warning can only move
        // earlier than the old fixed level, and 30% caps the nuisance
        // end so it never fires with a third of the charge left.
        // The late end of the Windows preset range: never Never (0)
        // in Maximum, never early enough to save with plenty left.
        clamp(
            "maximum_energy_saver_percent",
            &mut self.maximum_energy_saver_percent,
            10,
            30,
            &mut fixed,
        );
        clamp(
            "low_battery_warning_percent",
            &mut self.low_battery_warning_percent,
            10,
            30,
            &mut fixed,
        );
        // Never near-black, never so high the dim saves nothing.
        clamp(
            "efficient_dimmed_brightness_percent",
            &mut self.efficient_dimmed_brightness_percent,
            20,
            60,
            &mut fixed,
        );
        clamp(
            "browser_gpu_preference",
            &mut self.browser_gpu_preference,
            0,
            2,
            &mut fixed,
        );
        clamp(
            "efficient_memory_saver_level",
            &mut self.efficient_memory_saver_level,
            0,
            2,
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
        // Added GPU apps: exact paths, deduplicated case-insensitively
        // (Windows paths are), choice clamped to the four offered.
        // A moved or deleted exe is kept and named in Settings, never
        // silently dropped: the user may plug the drive back in.
        {
            let before = self.gpu_apps.len();
            let mut seen: Vec<String> = Vec::new();
            let mut cleaned: Vec<GpuApp> = Vec::new();
            for app in self.gpu_apps.iter() {
                let path = app.path.trim().trim_matches('"').to_string();
                if path.is_empty() || path.len() > 512 {
                    continue;
                }
                let key = path.to_ascii_lowercase();
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key);
                cleaned.push(GpuApp {
                    path,
                    preference: app.preference.min(3),
                });
            }
            if cleaned.len() > 64 {
                fixed.push(format!(
                    "gpu_apps had {} entries, kept the first 64",
                    cleaned.len()
                ));
                cleaned.truncate(64);
            }
            if cleaned.len() != before {
                fixed.push(format!(
                    "gpu_apps: removed {} blank, duplicate or over-long entr{}",
                    before - cleaned.len(),
                    if before - cleaned.len() == 1 {
                        "y"
                    } else {
                        "ies"
                    }
                ));
            }
            self.gpu_apps = cleaned;
        }
        fixed
    }

    /// Cross-field warnings for the Settings page. Not errors: the values
    /// still apply, they just look like a mistake.
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        // Per power source: Efficient must not outshine Maximum on
        // the same source. Comparing across sources hid the real
        // inversions and flagged harmless ones.
        if self.efficient_brightness_plugged > self.maximum_brightness {
            w.push(format!(
                "Efficient brightness plugged in ({}%) is higher than Maximum brightness plugged in ({}%).",
                self.efficient_brightness_plugged, self.maximum_brightness
            ));
        }
        if self.efficient_brightness > self.maximum_brightness_battery {
            w.push(format!(
                "Efficient brightness on battery ({}%) is higher than Maximum brightness on battery ({}%).",
                self.efficient_brightness, self.maximum_brightness_battery
            ));
        }
        if self.maximum_brightness_battery > self.maximum_brightness {
            w.push(format!(
                "Maximum brightness on battery ({}%) is higher than plugged in ({}%).",
                self.maximum_brightness_battery, self.maximum_brightness
            ));
        }
        if self.efficient_brightness_plugged < self.efficient_brightness {
            w.push(format!(
                "Efficient brightness plugged in ({}%) is lower than on battery ({}%).",
                self.efficient_brightness_plugged, self.efficient_brightness
            ));
        }
        if self.maximum_refresh_hz > 0 && self.efficient_refresh_hz > self.maximum_refresh_hz {
            w.push(format!(
                "Efficient refresh ({} Hz) is higher than Maximum refresh ({} Hz).",
                self.efficient_refresh_hz, self.maximum_refresh_hz
            ));
        }
        // Smart Efficient (0) picks up to 120 Hz, so it can pass an
        // explicit Maximum below that ceiling.
        if self.efficient_refresh_hz == 0
            && self.maximum_refresh_hz > 0
            && self.maximum_refresh_hz < 120
        {
            w.push(format!(
                "Efficient refresh is smart (up to 120 Hz), which can be higher than Maximum refresh ({} Hz).",
                self.maximum_refresh_hz
            ));
        }
        // 1-23 Hz is not a panel rate; the slider can rest there
        // while editing, and saving turns it back to 0.
        if (1..24).contains(&self.maximum_refresh_hz) {
            w.push(format!(
                "Maximum refresh ({} Hz) is not a real panel rate; saving sets it to 0 (panel maximum).",
                self.maximum_refresh_hz
            ));
        }
        if (1..24).contains(&self.efficient_refresh_hz) {
            w.push(format!(
                "Efficient refresh ({} Hz) is not a real panel rate; saving sets it to 0 (smart).",
                self.efficient_refresh_hz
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
            w.push("Efficient screen-off timer on battery is longer than the sleep timer, so sleep will happen first.".into());
        }
        if self.efficient_monitor_plugged_minutes > self.efficient_standby_plugged_minutes {
            w.push("Efficient screen-off timer plugged in is longer than the sleep timer, so sleep will happen first.".into());
        }
        if self.efficient_standby_plugged_minutes < self.efficient_standby_minutes {
            w.push(format!(
                "Efficient sleep timer plugged in ({} min) is shorter than on battery ({} min).",
                self.efficient_standby_plugged_minutes, self.efficient_standby_minutes
            ));
        }
        if self.efficient_monitor_plugged_minutes < self.efficient_monitor_minutes {
            w.push(format!(
                "Efficient screen-off timer plugged in ({} min) is shorter than on battery ({} min).",
                self.efficient_monitor_plugged_minutes, self.efficient_monitor_minutes
            ));
        }
        if self.maximum_energy_saver_percent > self.efficient_energy_saver_percent {
            w.push(format!(
                "Maximum Energy Saver starts at {}% battery, earlier than Efficient at {}%.",
                self.maximum_energy_saver_percent, self.efficient_energy_saver_percent
            ));
        }
        if self.maximum_standby_minutes > 0
            && self.maximum_monitor_minutes > self.maximum_standby_minutes
        {
            w.push("Maximum screen-off timer plugged in is longer than the Maximum sleep timer plugged in, so sleep will happen first.".into());
        }
        if self.efficient_dimmed_brightness_percent >= self.efficient_brightness {
            w.push(format!(
                "Efficient idle dim ({}%) is not below Efficient brightness on battery ({}%), so the dim is capped below it and saves little.",
                self.efficient_dimmed_brightness_percent, self.efficient_brightness
            ));
        }
        if self.maximum_monitor_battery_minutes > self.maximum_standby_battery_minutes {
            w.push("Maximum screen-off timer on battery is longer than the Maximum sleep timer on battery, so sleep will happen first.".into());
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
        // A BOM from a text editor is not corruption.
        let text = text.trim_start_matches('\u{feff}');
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
        field!("maximum_brightness_battery", cfg.maximum_brightness_battery);
        field!(
            "efficient_brightness_plugged",
            cfg.efficient_brightness_plugged
        );
        field!("efficient_brightness", cfg.efficient_brightness);
        // Configs from before per-source brightness: derive the new
        // values exactly as the old table computed them, so an old
        // file changes nothing until the user moves a slider.
        if table.get("maximum_brightness_battery").is_none() {
            cfg.maximum_brightness_battery = cfg.maximum_brightness.clamp(10, 100).min(80);
        }
        if table.get("efficient_brightness_plugged").is_none() {
            cfg.efficient_brightness_plugged = cfg.efficient_brightness.clamp(10, 100).max(60);
        }
        field!("maximum_refresh_hz", cfg.maximum_refresh_hz);
        field!("efficient_refresh_hz", cfg.efficient_refresh_hz);
        field!("efficient_standby_minutes", cfg.efficient_standby_minutes);
        field!("efficient_monitor_minutes", cfg.efficient_monitor_minutes);
        field!(
            "efficient_standby_plugged_minutes",
            cfg.efficient_standby_plugged_minutes
        );
        field!(
            "efficient_monitor_plugged_minutes",
            cfg.efficient_monitor_plugged_minutes
        );
        // Configs from before per-source Efficient timers: derive the
        // plugged-in values exactly as the old table computed them
        // (battery timer, floored at 30 sleep / 10 screen), with the
        // battery value clamped first so no extra correction notes
        // appear, so an old file changes nothing until a slider moves.
        if table.get("efficient_standby_plugged_minutes").is_none() {
            cfg.efficient_standby_plugged_minutes =
                cfg.efficient_standby_minutes.clamp(1, 240).max(30);
        }
        if table.get("efficient_monitor_plugged_minutes").is_none() {
            cfg.efficient_monitor_plugged_minutes =
                cfg.efficient_monitor_minutes.clamp(1, 120).max(10);
        }
        field!("maximum_standby_minutes", cfg.maximum_standby_minutes);
        field!("maximum_monitor_minutes", cfg.maximum_monitor_minutes);
        field!(
            "maximum_standby_battery_minutes",
            cfg.maximum_standby_battery_minutes
        );
        field!(
            "maximum_monitor_battery_minutes",
            cfg.maximum_monitor_battery_minutes
        );
        field!(
            "efficient_energy_saver_percent",
            cfg.efficient_energy_saver_percent
        );
        field!(
            "maximum_energy_saver_percent",
            cfg.maximum_energy_saver_percent
        );
        field!(
            "low_battery_warning_percent",
            cfg.low_battery_warning_percent
        );
        field!(
            "efficient_dimmed_brightness_percent",
            cfg.efficient_dimmed_brightness_percent
        );
        field!("browser_gpu_preference", cfg.browser_gpu_preference);
        field!(
            "browser_hardware_acceleration",
            cfg.browser_hardware_acceleration
        );
        field!(
            "efficient_memory_saver_level",
            cfg.efficient_memory_saver_level
        );
        field!("apply_browser_policies", cfg.apply_browser_policies);
        field!("apply_startup_apps", cfg.apply_startup_apps);
        field!("apply_gpu_preferences", cfg.apply_gpu_preferences);
        field!("show_vendor_guidance", cfg.show_vendor_guidance);
        field!("check_updates", cfg.check_updates);
        // Older builds used this name for the same switch.
        if table.get("show_vendor_guidance").is_none() {
            field!("apply_vendor_profile", cfg.show_vendor_guidance);
        }
        // Lists salvage per element: one bad entry must not drop
        // the whole list (the next save would make the loss final).
        macro_rules! list_field {
            ($name:literal, $target:expr) => {
                if let Some(v) = table.get($name) {
                    match v.as_array() {
                        Some(items) => {
                            let mut kept = Vec::new();
                            let mut dropped = 0usize;
                            for item in items {
                                match item.as_str() {
                                    Some(text) => kept.push(text.to_string()),
                                    None => dropped += 1,
                                }
                            }
                            if dropped > 0 {
                                notes.push(format!(
                                    "Setting '{}' had {} unusable entr{}; the rest was kept.",
                                    $name,
                                    dropped,
                                    if dropped == 1 { "y" } else { "ies" }
                                ));
                            }
                            $target = kept;
                        }
                        None => notes.push(format!(
                            "Setting '{}' had an unusable value; its default is in use.",
                            $name
                        )),
                    }
                }
            };
        }
        list_field!("useful_startup_apps", cfg.useful_startup_apps);
        list_field!("junk_startup_apps", cfg.junk_startup_apps);
        list_field!("high_performance_gpu_apps", cfg.high_performance_gpu_apps);
        // Added GPU apps salvage per entry like the lists: one bad
        // table must not drop every app the user added.
        if let Some(v) = table.get("gpu_apps") {
            match v.as_array() {
                Some(items) => {
                    let mut kept = Vec::new();
                    let mut dropped = 0usize;
                    for item in items {
                        match item.clone().try_into::<GpuApp>() {
                            Ok(app) if !app.path.trim().is_empty() => kept.push(app),
                            _ => dropped += 1,
                        }
                    }
                    if dropped > 0 {
                        notes.push(format!(
                            "Setting 'gpu_apps' had {} unusable entr{}; the rest was kept.",
                            dropped,
                            if dropped == 1 { "y" } else { "ies" }
                        ));
                    }
                    cfg.gpu_apps = kept;
                }
                None => notes.push(
                    "Setting 'gpu_apps' had an unusable value; its default is in use.".into(),
                ),
            }
        }
        const KNOWN: &[&str] = &[
            "maximum_brightness",
            "maximum_brightness_battery",
            "efficient_brightness_plugged",
            "efficient_brightness",
            "maximum_refresh_hz",
            "efficient_refresh_hz",
            "efficient_standby_minutes",
            "efficient_monitor_minutes",
            "efficient_standby_plugged_minutes",
            "efficient_monitor_plugged_minutes",
            "maximum_standby_minutes",
            "maximum_monitor_minutes",
            "maximum_standby_battery_minutes",
            "maximum_monitor_battery_minutes",
            "efficient_energy_saver_percent",
            "maximum_energy_saver_percent",
            "low_battery_warning_percent",
            "efficient_dimmed_brightness_percent",
            "browser_gpu_preference",
            "browser_hardware_acceleration",
            "efficient_memory_saver_level",
            "apply_browser_policies",
            "apply_startup_apps",
            "apply_gpu_preferences",
            "show_vendor_guidance",
            "check_updates",
            "apply_vendor_profile",
            "useful_startup_apps",
            "junk_startup_apps",
            "high_performance_gpu_apps",
            "gpu_apps",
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

/// Exact (hive, key, value, kind) tuples a snapshot may ever restore:
/// every value this app writes today, plus the legacy values older
/// versions wrote, so an old backup still rolls back. A snapshot file
/// is data on disk, not a trusted instruction: rollback must never
/// write a value name this app never wrote, in a hive it never wrote
/// it in. Kind is the value type class the app writes ("dword",
/// "string", "binary"); the captured old value must match that class.
const SNAPSHOT_VALUE_ALLOWLIST: &[(&str, &str, &str, &str)] = &[
    // Legacy values (older versions wrote these; kept restorable).
    (
        "HKCU",
        r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications",
        "GlobalUserDisabled",
        "dword",
    ),
    (
        "HKCU",
        r"Software\Microsoft\Windows\CurrentVersion\Search",
        "BackgroundAppGlobalToggle",
        "dword",
    ),
    (
        "HKLM",
        r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling",
        "PowerThrottlingOff",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
        "AllowGameDVR",
        "dword",
    ),
    (
        "HKLM",
        r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
        "HwSchMode",
        "dword",
    ),
    ("HKCU", r"Control Panel\Desktop", "MenuShowDelay", "string"),
    // Current write plan.
    (
        "HKCU",
        r"Software\Microsoft\GameBar",
        "AutoGameModeEnabled",
        "dword",
    ),
    (
        "HKCU",
        r"Software\Microsoft\GameBar",
        "AllowAutoGameMode",
        "dword",
    ),
    (
        "HKCU",
        r"System\GameConfigStore",
        "GameDVR_Enabled",
        "dword",
    ),
    (
        "HKCU",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR",
        "AppCaptureEnabled",
        "dword",
    ),
    ("HKLM", MMCSS_KEY, "SystemResponsiveness", "dword"),
    ("HKLM", MMCSS_KEY, "NetworkThrottlingIndex", "dword"),
    (
        "HKLM",
        PRIORITY_CONTROL_KEY,
        "Win32PrioritySeparation",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Google\Chrome",
        "HighEfficiencyModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Google\Chrome",
        "MemorySaverModeSavings",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Google\Chrome",
        "BatterySaverModeAvailability",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Google\Chrome",
        "BackgroundModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Google\Chrome",
        "IntensiveWakeUpThrottlingEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Google\Chrome",
        "HardwareAccelerationModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\BraveSoftware\Brave",
        "HighEfficiencyModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\BraveSoftware\Brave",
        "MemorySaverModeSavings",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\BraveSoftware\Brave",
        "BatterySaverModeAvailability",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\BraveSoftware\Brave",
        "BackgroundModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\BraveSoftware\Brave",
        "IntensiveWakeUpThrottlingEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\BraveSoftware\Brave",
        "HardwareAccelerationModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "SleepingTabsEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "SleepingTabsTimeout",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "StartupBoostEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "BackgroundModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "IntensiveWakeUpThrottlingEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "HardwareAccelerationModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "EfficiencyModeEnabled",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "EfficiencyMode",
        "dword",
    ),
    (
        "HKLM",
        r"SOFTWARE\Policies\Microsoft\Edge",
        "BatterySaverModeAvailability",
        "dword",
    ),
];

/// Built-in Windows plans a snapshot must never name as created:
/// Balanced, High performance, Power saver, Ultimate Performance.
const BUILTIN_PLAN_GUIDS: &[&str] = &[
    BALANCED_GUID,
    "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
    "a1841308-3541-4fab-bc81-f71556f20b4a",
    "e9a42b02-d5df-448d-aa00-03f14749eb61",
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
    created_plan_guids: &[String],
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
    // Every created-plan GUID, singular and list alike: rollback
    // deletes these plans, so each must parse, be non-zero, differ
    // from the previous plan, and never name a built-in Windows plan.
    for guid_text in std::iter::once(&created_plan_guid.to_string())
        .chain(created_plan_guids.iter())
        .filter(|g| !g.is_empty())
    {
        let created = parse_guid_parts(guid_text)
            .ok_or_else(|| "snapshot created-plan GUID does not parse".to_string())?;
        if created == (0, 0, 0, [0; 8]) {
            return Err("snapshot created-plan GUID is the zero GUID".into());
        }
        if created == prev {
            return Err("snapshot created plan is also the previous plan".into());
        }
        if BUILTIN_PLAN_GUIDS
            .iter()
            .any(|builtin| guid_text.eq_ignore_ascii_case(builtin))
        {
            return Err("snapshot created plan is a built-in Windows plan".into());
        }
    }
    // 10-1000 Hz: high-refresh panels pass 480 Hz now, and rejecting
    // the app's own snapshot aborted every apply on such a panel.
    if display_hz != 0 && !(10..=1000).contains(&display_hz) {
        return Err(format!(
            "snapshot display rate {display_hz} Hz is not a real rate"
        ));
    }
    // Cap derived from the most this app can legitimately capture:
    // startup flips (128 listed apps x 4 approval targets) + GPU pins
    // (64 legacy names x 8 paths + 64 added apps) + the fixed write
    // plan, times preserving-merge accumulation across re-applies
    // (obsolete targets are kept so rollback stays exact). The old
    // 1600 cap eventually rejected the app's own preserved backup
    // and blocked every apply. Allowlist + byte cap still bound it.
    if registry.len() > 8192 {
        return Err("snapshot holds too many registry values".into());
    }
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for (hive, key, value, old) in registry {
        if value.is_empty() || value.len() > 512 || value.contains('\0') {
            return Err("snapshot value name is not sane".into());
        }
        // No duplicate targets: a second entry for the same value
        // could resurrect what the first entry deletes on rollback.
        let target = (
            hive.to_ascii_uppercase(),
            key.to_ascii_lowercase(),
            value.to_ascii_lowercase(),
        );
        if seen.contains(&target) {
            return Err("snapshot holds a duplicate registry target".into());
        }
        seen.push(target);
        let kind_ok = |kind: &str| {
            matches!(
                (kind, old),
                (_, None)
                    | ("dword", Some(RegVal::Dword(_)) | Some(RegVal::Qword(_)))
                    | ("string", Some(RegVal::Str(_)) | Some(RegVal::ExpandStr(_)))
                    | ("binary", Some(RegVal::Binary(_)))
            )
        };
        let exact = SNAPSHOT_VALUE_ALLOWLIST.iter().any(|(h, k, v, kind)| {
            hive.eq_ignore_ascii_case(h)
                && key.eq_ignore_ascii_case(k)
                && value.eq_ignore_ascii_case(v)
                && kind_ok(kind)
        });
        // GPU pins: HKCU or the signed-in user's HKU\\<SID> hive,
        // value is an exe path or the shared
        // DirectX global settings string, string values only.
        let gpu_hive_ok = hive.eq_ignore_ascii_case("HKCU")
            || (hive.len() > 4
                && hive[..4].eq_ignore_ascii_case("HKU\\")
                && is_plausible_sid(&hive[4..]));
        let gpu_pin = gpu_hive_ok
            && key.eq_ignore_ascii_case(GPU_PREF_KEY)
            && (value.to_ascii_lowercase().ends_with(".exe")
                || value.eq_ignore_ascii_case(DIRECTX_GLOBAL_VALUE))
            && kind_ok("string");
        // Startup approval: either hive, Run/Run32 approval keys,
        // app-name values, binary approval blobs only.
        let startup = (hive.eq_ignore_ascii_case("HKCU") || hive.eq_ignore_ascii_case("HKLM"))
            && (key.eq_ignore_ascii_case(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
            ) || key.eq_ignore_ascii_case(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32",
            ))
            && value.len() <= 128
            && !value.contains('\\')
            && kind_ok("binary");
        if !exact && !gpu_pin && !startup {
            return Err(format!(
                "snapshot registry target '{hive} {key}\\{value}' is not one this app writes"
            ));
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
/// Is the active plan one this app created? Identity is the GUID
/// the snapshot recorded, not the display name: a renamed mode plan
/// is still ours (name-only checks overwrote the original backup),
/// and a user's own plan that happens to share the name is not.
/// With no usable snapshot, or a legacy snapshot that recorded no
/// created GUIDs, the name is the only evidence and still counts.
pub fn active_is_mode_plan(
    active_guid: &str,
    active_name: &str,
    created_guids: &[String],
    snapshot_usable: bool,
) -> bool {
    if created_guids
        .iter()
        .any(|g| g.eq_ignore_ascii_case(active_guid))
    {
        return true;
    }
    let name_is_mode =
        active_name == Mode::Maximum.plan_name() || active_name == Mode::Efficient.plan_name();
    name_is_mode && (!snapshot_usable || created_guids.is_empty())
}

pub fn plan_backup(
    active_is_mode: bool,
    snapshot_usable: bool,
    schemes: &[(String, String)],
) -> BackupPlan {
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

/// Built-in Windows plans and the Windows 11 overlay schemes are never
/// deleted and never adopted as a mode plan, even when one carries a
/// mode name (a renamed Balanced must not become deletable).
pub fn is_protected_plan_guid(guid: &str) -> bool {
    BUILTIN_PLAN_GUIDS
        .iter()
        .chain([POWER_MODE_BEST_PERFORMANCE, POWER_MODE_BEST_EFFICIENCY].iter())
        .any(|protected| guid.eq_ignore_ascii_case(protected))
}

/// The duplicate cleanup one apply performs, decided purely so the
/// selection rules are unit-testable without Windows. Exactly one
/// plan per mode survives: the freshly built plan for the applied
/// mode, and one kept plan for the other mode (the caller creates it
/// when `keep` for that mode is None). Every other plan carrying an
/// exact mode name is deleted, whichever copy or version created it,
/// plus recorded plans the user renamed away from a mode name.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PlanDedup {
    pub keep_maximum: Option<String>,
    pub keep_efficient: Option<String>,
    /// GUIDs to delete, in scheme order, never the active plan,
    /// never a built-in or overlay scheme, never another name.
    pub delete: Vec<String>,
    /// Built-in/overlay schemes carrying a mode name: left alone and
    /// reported, because they cannot be deleted or adopted.
    pub protected_mode_named: Vec<String>,
    /// Set when the rollback target itself is a duplicate being
    /// deleted: the snapshot must be retargeted to this (GUID, name)
    /// before any deletion, so rollback is never stranded. When no
    /// valid target exists the duplicate is kept instead and this
    /// stays None.
    pub rollback_target: Option<(String, String)>,
}

impl PlanDedup {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn keep(&self, mode: Mode) -> Option<&str> {
        match mode {
            Mode::Maximum => self.keep_maximum.as_deref(),
            Mode::Efficient => self.keep_efficient.as_deref(),
        }
    }
}

/// Decide the cleanup from every plan on the machine as (GUID, name).
/// Keeper preference per mode: the plan this apply just built (applied
/// mode), else the active plan, else the most recently recorded GUID
/// from the backup snapshot, else the first plan with that name.
/// `rollback_guid` is the snapshot's previous-plan GUID.
pub fn plan_dedup(
    schemes: &[(String, String)],
    applied: Mode,
    new_plan_guid: &str,
    active_guid: Option<&str>,
    recorded_guids: &[String],
    rollback_guid: &str,
) -> PlanDedup {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let candidates = |mode: Mode| -> Vec<&(String, String)> {
        let mut out: Vec<&(String, String)> = Vec::new();
        for scheme in schemes {
            if scheme.1 == mode.plan_name()
                && !is_protected_plan_guid(&scheme.0)
                && !out.iter().any(|seen| same(&seen.0, &scheme.0))
            {
                out.push(scheme);
            }
        }
        out
    };
    let keeper = |mode: Mode| -> Option<String> {
        if mode == applied && !new_plan_guid.is_empty() && !is_protected_plan_guid(new_plan_guid) {
            return Some(new_plan_guid.to_string());
        }
        let found = candidates(mode);
        if let Some(active) = active_guid {
            if let Some(scheme) = found.iter().find(|scheme| same(&scheme.0, active)) {
                return Some(scheme.0.clone());
            }
        }
        for recorded in recorded_guids.iter().rev() {
            if let Some(scheme) = found.iter().find(|scheme| same(&scheme.0, recorded)) {
                return Some(scheme.0.clone());
            }
        }
        found.first().map(|scheme| scheme.0.clone())
    };
    let keep_maximum = keeper(Mode::Maximum);
    let keep_efficient = keeper(Mode::Efficient);
    let is_keeper = |guid: &str| {
        [&keep_maximum, &keep_efficient]
            .into_iter()
            .flatten()
            .any(|keep| same(keep, guid))
    };
    let mut delete: Vec<String> = Vec::new();
    let push_delete = |guid: &str, delete: &mut Vec<String>| {
        if !is_keeper(guid)
            && !is_protected_plan_guid(guid)
            && !active_guid.is_some_and(|active| same(active, guid))
            && !delete.iter().any(|seen| same(seen, guid))
        {
            delete.push(guid.to_string());
        }
    };
    for mode in [Mode::Maximum, Mode::Efficient] {
        for scheme in candidates(mode) {
            push_delete(&scheme.0, &mut delete);
        }
    }
    // Recorded plans renamed away from both mode names are still this
    // app's creations: left behind they accumulate invisibly. The
    // rollback target is exempt; it is not a named duplicate.
    for recorded in recorded_guids {
        if let Some(scheme) = schemes.iter().find(|scheme| same(&scheme.0, recorded)) {
            if scheme.1 != Mode::Maximum.plan_name()
                && scheme.1 != Mode::Efficient.plan_name()
                && !same(&scheme.0, rollback_guid)
            {
                push_delete(&scheme.0, &mut delete);
            }
        }
    }
    let protected_mode_named: Vec<String> = schemes
        .iter()
        .filter(|scheme| {
            is_protected_plan_guid(&scheme.0)
                && (scheme.1 == Mode::Maximum.plan_name()
                    || scheme.1 == Mode::Efficient.plan_name())
        })
        .map(|scheme| scheme.0.clone())
        .collect();
    // The rollback target is one of the duplicates going away (the
    // plan that was active before this apply, from another copy):
    // retarget the snapshot before deleting, Balanced first, then any
    // surviving non-mode plan, then the kept other-mode plan. With no
    // valid target at all, keep the duplicate rather than strand
    // rollback on a deleted plan.
    let mut rollback_target = None;
    if !rollback_guid.is_empty() && delete.iter().any(|guid| same(guid, rollback_guid)) {
        let mode_named =
            |name: &str| name == Mode::Maximum.plan_name() || name == Mode::Efficient.plan_name();
        let surviving = |scheme: &&(String, String)| {
            !delete.iter().any(|guid| same(guid, &scheme.0)) && !same(&scheme.0, new_plan_guid)
        };
        let target = schemes
            .iter()
            .find(|scheme| {
                surviving(scheme) && same(&scheme.0, BALANCED_GUID) && !mode_named(&scheme.1)
            })
            .or_else(|| {
                schemes
                    .iter()
                    .find(|scheme| surviving(scheme) && !mode_named(&scheme.1))
            })
            .or_else(|| schemes.iter().find(|scheme| same(&scheme.0, BALANCED_GUID)))
            .map(|scheme| {
                (
                    scheme.0.clone(),
                    if scheme.1.is_empty() {
                        "Balanced".to_string()
                    } else {
                        scheme.1.clone()
                    },
                )
            })
            .or_else(|| {
                let other_keep = match applied {
                    Mode::Maximum => keep_efficient.clone(),
                    Mode::Efficient => keep_maximum.clone(),
                };
                other_keep.map(|guid| (guid, applied.other().plan_name()))
            });
        match target {
            Some(target) => rollback_target = Some(target),
            None => delete.retain(|guid| !same(guid, rollback_guid)),
        }
    }
    PlanDedup {
        keep_maximum,
        keep_efficient,
        delete,
        protected_mode_named,
        rollback_target,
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
            // Smart bound (0): halving a high-refresh panel saves
            // real power; dropping 240 Hz straight to 60 throws away
            // smoothness for little extra. An explicit rate, 60
            // included, is the user's word.
            if cfg.efficient_refresh_hz > 0 && rates.contains(&cfg.efficient_refresh_hz) {
                Some(cfg.efficient_refresh_hz)
            } else if let Some(r) = rates.iter().copied().rev().find(|r| *r <= 120) {
                Some(r)
            } else {
                rates.first().copied()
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
    /// Launchers and games are pinned to the discrete GPU in both
    /// modes. Browsers follow the Settings GPU choice per mode and
    /// power source; chat apps go integrated in Efficient.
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
    /// Battery charge power in watts while plugged in and charging,
    /// when readable. Same battery-driver read as discharge; some
    /// batteries report only discharging rates, then this stays None
    /// and no charge estimate is shown instead of an invented one.
    #[serde(default)]
    pub charge_watts: Option<f32>,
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
    /// Free bytes available to the caller on the system volume, from
    /// GetDiskFreeSpaceExW (quota-aware). None when unreadable, shown
    /// as unknown and never diagnosed as a problem. Read-only: the
    /// app never deletes files or changes cleanup settings.
    #[serde(default)]
    pub storage_free_bytes: Option<u64>,
    /// Battery design / full-charge capacity in mWh and cycle count.
    #[serde(default)]
    pub battery_design_mwh: Option<u32>,
    #[serde(default)]
    pub battery_full_mwh: Option<u32>,
    #[serde(default)]
    pub battery_cycles: Option<u32>,
    /// Battery pack temperature in tenths of a degree Celsius, when the
    /// battery driver reports it. Optional in the Windows battery API:
    /// many packs never answer, then this stays None and no temperature
    /// is invented from CPU or case sensors.
    #[serde(default)]
    pub battery_temperature_tenths_c: Option<i32>,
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
    /// Hibernate state from the explicit HibernateEnabled registry
    /// value: Some(false) only when Windows reports 0, which disables
    /// hibernate outright; None when the value is absent or unreadable,
    /// shown as unknown and never diagnosed as a problem.
    #[serde(default)]
    pub hibernate_enabled: Option<bool>,
    /// Hibernation file type from the explicit HiberFileType registry
    /// value: Some(true) only for the reduced type (1), which supports
    /// Fast Startup only, never hibernate or hybrid sleep, unless a
    /// custom HiberFileSizePercent of 40 or more makes it a full file;
    /// Some(false) for the full type (2) or that custom size; None when
    /// absent, unreadable or another value, shown as unknown and never
    /// diagnosed as a problem.
    #[serde(default)]
    pub hiberfile_reduced: Option<bool>,
    /// Fast Startup state from the explicit HiberbootEnabled registry
    /// value: Some(true) when Shut Down hibernates the kernel session
    /// instead of powering off cleanly, Some(false) for a full
    /// power-off; None when absent or unreadable, shown as unknown.
    /// Neither state is a problem, so it is never diagnosed; the app
    /// never changes it.
    #[serde(default)]
    pub fast_startup_enabled: Option<bool>,
    /// Sleep model from GetPwrCapabilities: Some(true) when Windows
    /// reports the S0 low power idle model (Modern Standby), Some(false)
    /// when it reports that model unsupported; None when the query
    /// fails, shown as unknown. Neither model is a problem, so it is
    /// never diagnosed; the app never changes it, and no registry
    /// override is ever suggested.
    #[serde(default)]
    pub modern_standby: Option<bool>,
    /// S3 sleep support from the same GetPwrCapabilities query:
    /// Some(true) when the OS supports sleep state S3, Some(false)
    /// when it does not; None when the query fails.
    #[serde(default)]
    pub s3_sleep: Option<bool>,
    /// Power Throttling off switch from the explicit
    /// PowerThrottlingOff registry value: Some(true) only for 1,
    /// which turns Windows Power Throttling off system-wide so
    /// background work is no longer held to the most
    /// energy-efficient modes; Some(false) only for an explicit 0;
    /// None when absent, unreadable or another value, shown as
    /// unknown and never diagnosed as a problem. Read-only: the
    /// app never writes this value in either mode.
    #[serde(default)]
    pub power_throttling_off: Option<bool>,
    /// Hardware-accelerated GPU scheduling from the explicit
    /// HwSchMode registry value: Some(true) only for 2, where a
    /// supported GPU schedules its own work instead of the CPU;
    /// Some(false) only for 1; None when absent, unreadable or
    /// another value, where Windows and the driver use their
    /// default, shown as unknown. Read-only: results vary by
    /// GPU and driver and a change needs a restart, so neither
    /// state is diagnosed and the app never writes this value.
    #[serde(default)]
    pub gpu_scheduling: Option<bool>,
    /// Memory integrity from the explicit Enabled registry value
    /// under DeviceGuard Scenarios: Some(true) only for 1, where
    /// kernel mode code integrity runs in the hypervisor-protected
    /// environment; Some(false) only for 0; None when absent,
    /// unreadable or another value, where Windows may still enable
    /// it by default on eligible machines, shown as unknown.
    /// Read-only: it is a security protection with a performance
    /// cost that is bigger on older processors, so neither state
    /// is diagnosed, turning it off is never suggested, and the
    /// app never writes this value.
    #[serde(default)]
    pub memory_integrity: Option<bool>,
    /// Secure Boot state from the explicit UEFISecureBootEnabled
    /// registry value: Some(true) only for 1, where Windows
    /// reports Secure Boot enabled; Some(false) only for 0, where
    /// Windows reports it off; None when absent, unreadable or
    /// another value (legacy boot, unsupported firmware or an
    /// older scan), shown as unknown and never diagnosed.
    /// Read-only: the value reports firmware state and editing it
    /// enables nothing, so the app never writes it and never
    /// changes firmware or security settings.
    #[serde(default)]
    pub secure_boot: Option<bool>,
    /// User Account Control framework state from the explicit
    /// EnableLUA registry value under
    /// SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System,
    /// the value behind "Run all administrators in Admin Approval
    /// Mode": Some(true) only for 1, the default, where
    /// administrators run with a standard token until an
    /// elevation prompt approves full rights; Some(false) only
    /// for 0, where UAC is off entirely and administrators run
    /// with full rights with no prompt; None when absent,
    /// unreadable or another value, shown as unknown and never
    /// diagnosed. Read-only: changing it needs a restart and it
    /// is a security choice, so the app never writes it.
    #[serde(default)]
    pub uac_enabled: Option<bool>,
    /// Administrator elevation prompt behaviour from the explicit
    /// ConsentPromptBehaviorAdmin registry value in the same key:
    /// Some(true) only for 0, "elevate without prompting", the
    /// Never notify slider level where UAC stays on but approves
    /// administrator elevation silently; Some(false) only for
    /// 1-5, the prompting behaviours; None when absent,
    /// unreadable or another value. Only meaningful while
    /// uac_enabled is Some(true). Read-only: the app never
    /// writes it.
    #[serde(default)]
    pub uac_never_notify: Option<bool>,
    /// Delete notifications (TRIM/UNMAP) policy switch from the
    /// explicit DisableDeleteNotification value under
    /// SYSTEM\CurrentControlSet\Policies: Some(true) only for 1,
    /// which Microsoft documents as disabling delete
    /// notifications for all volumes; Some(false) only for 0,
    /// the documented default that enables them; None when
    /// absent, unreadable or another value. Read-only: a policy
    /// set by an administrator is theirs to remove, and this app
    /// never writes the value.
    #[serde(default)]
    pub delete_notify_policy_disabled: Option<bool>,
    /// NTFS delete notifications switch from the explicit
    /// NtfsDisableDeleteNotify value under
    /// SYSTEM\CurrentControlSet\Control\FileSystem, the value
    /// behind fsutil behavior DisableDeleteNotify for NTFS:
    /// Some(true) only for 1 (notifications off, so an SSD is
    /// never told which blocks a delete freed), Some(false) only
    /// for 0 (notifications on); None when absent, unreadable or
    /// another value, shown as unknown rather than claiming the
    /// Windows default. Either switch at 1 means Windows is set
    /// not to send them; an explicit 0 only proves Windows sends
    /// them, not that the drive or controller passes them on.
    /// Read-only: this app never writes the value or runs fsutil.
    #[serde(default)]
    pub ntfs_delete_notify_disabled: Option<bool>,
    /// Windows firewall profiles explicitly off, as stable codes:
    /// "domain", "private" and "public", from the explicit
    /// EnableFirewall value under each profile node of
    /// SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\
    /// FirewallPolicy (DomainProfile, StandardProfile for private,
    /// PublicProfile): 0 is off, 1 is on. Some(empty) means every
    /// profile was read and none was off; None means at least one
    /// profile could not be read and none was found off, shown as
    /// unknown and never diagnosed, because an absent value is not
    /// proof of either state here. Read-only: the firewall is a
    /// security choice, another provider may manage it, and this
    /// app never writes these values or changes firewall settings.
    #[serde(default)]
    pub firewall_off_profiles: Option<Vec<String>>,
    /// Automatic Windows updates disabled by policy, from the
    /// explicit NoAutoUpdate value under
    /// SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU:
    /// Some(true) only for 1, which Microsoft documents as
    /// disabling Automatic Updates so available updates must be
    /// downloaded and installed manually; Some(false) only for
    /// 0, the documented enabling value; None when absent,
    /// unreadable or another value, shown as unknown and never
    /// diagnosed, because no policy value does not prove what
    /// the Settings pause state or another servicing route is
    /// doing. Read-only: updates are a security choice and may
    /// be managed another way, so this app never writes the
    /// value or changes update settings.
    #[serde(default)]
    pub automatic_updates_disabled: Option<bool>,
    /// Pending-restart markers found by the scan, as stable codes:
    /// "windows-update", "component-servicing" and
    /// "pending-file-rename". Some(empty) means every marker was
    /// read and none was present; None means at least one marker
    /// could not be read and none was found, shown as unknown and
    /// never diagnosed. Read-only: the app never restarts Windows
    /// and never deletes or clears a marker.
    #[serde(default)]
    pub restart_pending_reasons: Option<Vec<String>>,
    /// Seconds since Windows started, from GetTickCount64 at scan
    /// time. The elapsed time includes sleep and hibernation, so
    /// it is not awake time, and with Fast Startup a Shut Down
    /// hibernates the kernel instead of restarting it, so a long
    /// value can span many shutdowns; only Restart is the full
    /// cycle. None when unreadable (non-Windows stub, older scan),
    /// shown as unknown. A long uptime alone is never diagnosed:
    /// always-on machines are a choice, not a fault.
    #[serde(default)]
    pub uptime_seconds: Option<u64>,
    /// Battery/Energy Saver state right now, from the
    /// SystemStatusFlag of GetSystemPowerStatus at scan time:
    /// Some(true) only for 1 (saver on), Some(false) only for 0
    /// (saver off); None when the query fails or reports another
    /// value, shown as unknown. This is the live state, not the
    /// threshold a mode sets: saver can be on by hand or by the
    /// level Windows already had, and it explains a dimmer screen
    /// and held-back background work that neither mode asked for.
    /// Neither state is a problem, so it is never diagnosed, and
    /// the app never turns saver on or off directly; modes only
    /// set the threshold row.
    #[serde(default)]
    pub energy_saver_on: Option<bool>,
    /// Visible display monitors on the desktop at scan time, from
    /// GetSystemMetrics(SM_CMONITORS): Microsoft documents that it
    /// counts only visible display monitors, not the invisible
    /// pseudo-monitors of mirroring drivers. None when the query
    /// returns zero or less, on the non-Windows stub, or in an
    /// older scan, shown as unknown. An extra display can keep a
    /// graphics processor awake depending on how its port is
    /// wired, which is a real battery cost on some laptops and no
    /// cost at all on others, so the count is named as context
    /// and never diagnosed as a problem. Read-only: the app never
    /// changes the display setup.
    #[serde(default)]
    pub display_count: Option<u32>,
    /// Incoming Remote Desktop connections allowed, resolved
    /// from the explicit fDenyTSConnections values: the local
    /// switch under SYSTEM\\CurrentControlSet\\Control\\
    /// Terminal Server (0 allows, 1 denies) and the policy
    /// value under SOFTWARE\\Policies\\Microsoft\\Windows NT\\
    /// Terminal Services, where 1 blocks connections whatever
    /// the local switch says. Some(true) only for local 0 with
    /// no blocking policy read; Some(false) for local 1 or a
    /// blocking policy; None when the local value is absent,
    /// unreadable or another value, or the policy could not be
    /// read beside a local 0, shown as unknown and never
    /// diagnosed. Read-only: Remote Desktop is a security
    /// choice, so this app never writes either value.
    #[serde(default)]
    pub remote_desktop_allowed: Option<bool>,
    /// Memory commit at scan time, in bytes, from
    /// GetPerformanceInfo (CommitTotal, CommitLimit and
    /// CommitPeak pages times PageSize): currently committed
    /// memory, the most that can be committed without
    /// extending the paging file(s) and the peak committed
    /// since Windows started. The limit is backed by RAM plus
    /// paging files and is a soft limit when the paging file
    /// can grow, so a high share is context, never diagnosed
    /// as a problem on one snapshot. None when the query
    /// fails or in an older scan, shown as unknown.
    /// Read-only: the app never changes paging-file settings.
    #[serde(default)]
    pub commit_used_bytes: Option<u64>,
    #[serde(default)]
    pub commit_limit_bytes: Option<u64>,
    #[serde(default)]
    pub commit_peak_bytes: Option<u64>,
    pub notes: Vec<String>,
}

/// Plain label for one Windows firewall profile code. Unknown
/// codes (a newer scan read by an older build) stay named as
/// unknown instead of being dropped or guessed at.
pub fn firewall_profile_label(code: &str) -> &str {
    match code {
        "domain" => "domain",
        "private" => "private",
        "public" => "public",
        _ => "an unknown profile",
    }
}

/// Registry node name for one firewall profile code, for evidence
/// lines. Unknown codes name no node.
fn firewall_profile_node(code: &str) -> &str {
    match code {
        "domain" => "DomainProfile",
        "private" => "StandardProfile",
        "public" => "PublicProfile",
        _ => "an unknown profile node",
    }
}

/// Plain label for one pending-restart marker code. Unknown codes
/// (a newer scan read by an older build) stay named as unknown
/// instead of being dropped or guessed at.
pub fn restart_pending_label(code: &str) -> &str {
    match code {
        "windows-update" => "Windows Update",
        "component-servicing" => "Windows component servicing",
        "pending-file-rename" => "pending file rename operations",
        _ => "an unknown restart marker",
    }
}

/// Plain label for a Windows uptime in seconds: minutes under an
/// hour, hours and minutes under a day, days, hours and minutes
/// beyond. Seconds are dropped; the scan is a snapshot, not a
/// stopwatch, and the value includes sleep and hibernation.
pub fn uptime_label(seconds: u64) -> String {
    let minutes = seconds / 60;
    if minutes < 1 {
        return "under 1 min".to_string();
    }
    if minutes < 60 {
        return format!("{minutes} min");
    }
    let (hours, mins) = (minutes / 60, minutes % 60);
    if hours < 24 {
        return format!("{hours} h {mins} min");
    }
    format!("{} d {} h {} min", hours / 24, hours % 24, mins)
}

/// Plain label for the visible display count. Zero is not a real
/// desktop, so it reads unknown like an unread value instead of
/// claiming no display. The battery clause only appears with a
/// battery and more than one display, and says can, not does:
/// whether an extra display keeps a graphics processor awake
/// depends on how the port is wired.
pub fn display_count_label(count: Option<u32>, has_battery: bool) -> String {
    match count {
        Some(1) => "1 visible display".to_string(),
        Some(n) if n > 1 && has_battery => format!(
            "{n} visible displays (an extra display can keep a graphics processor awake, depending on how its port is wired, so battery use can stay higher even for light work)"
        ),
        Some(n) if n > 1 => format!("{n} visible displays"),
        _ => "unknown".to_string(),
    }
}

/// Plain label for memory commit at scan time. Unknown unless
/// both the committed amount and a nonzero limit were read;
/// the peak clause only appears when the peak was read too.
/// Percentages are shown as measured, never capped: a peak
/// above today's limit is real when the limit has shrunk.
pub fn memory_commit_label(used: Option<u64>, limit: Option<u64>, peak: Option<u64>) -> String {
    let (Some(used), Some(limit)) = (used, limit) else {
        return "unknown".to_string();
    };
    if limit == 0 {
        return "unknown".to_string();
    }
    let gb = |bytes: u64| bytes as f64 / 1_073_741_824.0;
    let percent = (used as f64 / limit as f64 * 100.0).round() as u64;
    format!(
        "{:.1} GB of {:.1} GB limit now ({percent}%){}, backed by RAM plus paging files; the limit can grow when Windows manages the paging file, and programs can fail to get memory as commit nears it even while RAM looks free",
        gb(used),
        gb(limit),
        match peak {
            Some(peak) => format!(", peak {:.1} GB since Windows started", gb(peak)),
            None => String::new(),
        }
    )
}

/// Resolve incoming Remote Desktop from the two explicit
/// fDenyTSConnections values (0 allows, 1 denies). A blocking
/// policy (1) denies whatever the local switch says; a local
/// deny (1) denies; a local allow (0) only counts when the
/// policy side was actually read and did not block, because an
/// unread policy could be the one holding it closed. Anything
/// else stays unknown.
pub fn resolve_remote_desktop(
    local: Option<u32>,
    policy: Option<u32>,
    policy_readable: bool,
) -> Option<bool> {
    match (local, policy) {
        (_, Some(1)) => Some(false),
        (Some(1), _) => Some(false),
        (Some(0), _) if policy_readable => Some(true),
        _ => None,
    }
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
                "Storage (system drive): {}{}{}{}",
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
                },
                match self.storage_free_bytes {
                    Some(bytes) => format!(", {} free", storage_free_label(bytes)),
                    None => ", free space unknown".to_string(),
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
            if self.has_battery
                || self.battery_percent.is_some()
                || self.discharge_watts.is_some()
                || self.charge_watts.is_some()
            {
                format!(
                    "Battery: {} / {}{}{}",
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
                            let estimate = battery_runtime_minutes(
                                self.battery_percent,
                                self.battery_full_mwh,
                                self.discharge_watts,
                            )
                            .map(|m| format!(", {}", battery_runtime_label(m)))
                            .unwrap_or_default();
                            format!(", discharging about {w:.1} W{estimate}")
                        }
                        _ => String::new(),
                    },
                    match self.charge_watts {
                        Some(w) if self.on_ac == Some(true) => {
                            let estimate = battery_charge_minutes(
                                self.battery_percent,
                                self.battery_full_mwh,
                                self.charge_watts,
                            )
                            .map(|m| format!(", {}", battery_charge_label(m)))
                            .unwrap_or_default();
                            format!(", charging about {w:.1} W{estimate}")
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
                        "design {:.1} Wh, full {:.1} Wh{}{}",
                        d as f64 / 1000.0,
                        f as f64 / 1000.0,
                        cycles
                            .map(|c| format!(", {c} cycles"))
                            .unwrap_or_else(|| ", cycles unknown".to_string()),
                        self.battery_temperature_tenths_c
                            .map(|t| format!(", {}", battery_temperature_label(t)))
                            .unwrap_or_else(|| ", temperature unknown".to_string())
                    ),
                    _ if self.has_battery => match self.battery_temperature_tenths_c {
                        Some(t) => format!(
                            "capacity and cycles unknown, {}",
                            battery_temperature_label(t)
                        ),
                        None => "capacity, cycles and temperature unknown".to_string(),
                    },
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
                "Hibernate: {}",
                match (self.hibernate_enabled, self.hiberfile_reduced) {
                    (Some(false), _) => "disabled in Windows",
                    (_, Some(true)) => "reduced file (Fast Startup only)",
                    (Some(true), Some(false)) => "enabled (full file)",
                    // Enabled but file type unread: reduced-only is
                    // not ruled out, so full hibernate is not claimed.
                    (Some(true), None) => "enabled (file type unknown)",
                    (None, _) => "unknown",
                }
            ),
            format!(
                "Fast Startup: {}",
                match (self.hibernate_enabled, self.fast_startup_enabled) {
                    (Some(false), _) => "unavailable (hibernate disabled)",
                    (Some(true), Some(true)) =>
                        "on (Shut Down hibernates the kernel; Restart is the full cycle)",
                    (_, Some(false)) => "off (Shut Down is a full power-off)",
                    // Hibernate itself unread: Fast Startup cannot
                    // be claimed from its switch alone.
                    _ => "unknown",
                }
            ),
            format!(
                "Sleep model: {}",
                match (self.modern_standby, self.s3_sleep) {
                    (Some(true), _) =>
                        "Modern Standby (S0 low power idle; instant wake, background activity in standby)",
                    (Some(false), Some(true)) =>
                        "S3 sleep (traditional sleep to RAM, no background activity)",
                    (Some(false), Some(false)) =>
                        "no Modern Standby or S3 reported (hibernate is the deep state)",
                    _ => "unknown",
                }
            ),
            format!(
                "Power throttling: {}",
                match self.power_throttling_off {
                    Some(true) =>
                        "disabled system-wide (background work is not held to efficient modes)",
                    Some(false) => "not forced off",
                    None => "unknown",
                }
            ),
            format!(
                "GPU scheduling: {}",
                match self.gpu_scheduling {
                    Some(true) =>
                        "on (supported GPU schedules its own work; a change needs a restart)",
                    Some(false) => "off (CPU schedules GPU work)",
                    None => "unknown (no explicit setting; Windows/driver default)",
                }
            ),
            format!(
                "Memory integrity: {}",
                match self.memory_integrity {
                    Some(true) =>
                        "configured on (kernel code checks run in the hypervisor; a change needs a restart)",
                    Some(false) =>
                        "configured off (kernel code checks run in the normal kernel)",
                    None =>
                        "unknown (no explicit setting; Windows may still enable it by default)",
                }
            ),
            format!(
                "Secure Boot: {}",
                match self.secure_boot {
                    Some(true) =>
                        "on as Windows reports it (startup software is checked against trusted signatures)",
                    Some(false) =>
                        "off as Windows reports it (startup software is not checked against trusted signatures)",
                    None => "unknown",
                }
            ),
            format!(
                "User Account Control: {}",
                match (self.uac_enabled, self.uac_never_notify) {
                    (Some(false), _) =>
                        "off (administrators run with full rights and apps are not asked before system changes; turning it back on needs a restart)",
                    (Some(true), Some(true)) =>
                        "on but set to Never notify (administrator elevation is approved without a prompt)",
                    (Some(true), Some(false)) =>
                        "on (administrator approval mode is enabled, so apps must ask before administrator changes)",
                    (Some(true), None) => "on (prompt level unknown)",
                    (None, _) => "unknown",
                }
            ),
            format!(
                "SSD TRIM (delete notifications): {}",
                match (
                    self.delete_notify_policy_disabled,
                    self.ntfs_delete_notify_disabled
                ) {
                    (Some(true), _) =>
                        "off by Windows policy for all volumes (an SSD is not told which blocks deletes freed)",
                    (_, Some(true)) =>
                        "off for NTFS in Windows (an SSD is not told which blocks deletes freed)",
                    // On only when BOTH switches were read as on:
                    // one read switch beside an unread one proves
                    // nothing about the unread switch.
                    (Some(false), Some(false)) =>
                        "on in Windows (Windows sends them; whether the drive and controller pass them on is not proven by this)",
                    (None, None) => "unknown (no explicit Windows setting read)",
                    _ => "unknown (only one of the two Windows switches could be read)",
                }
            ),
            format!(
                "Windows firewall: {}",
                match &self.firewall_off_profiles {
                    Some(profiles) if profiles.is_empty() =>
                        "on for the domain, private and public profiles".to_string(),
                    Some(profiles) => format!(
                        "off for the {} profile{} (unsolicited network connections on that kind of network are not filtered by Windows)",
                        profiles
                            .iter()
                            .map(|c| firewall_profile_label(c))
                            .collect::<Vec<_>>()
                            .join(", "),
                        if profiles.len() == 1 { "" } else { "s" }
                    ),
                    None => "unknown".to_string(),
                }
            ),
            format!(
                "Automatic Windows updates: {}",
                match self.automatic_updates_disabled {
                    Some(true) =>
                        "disabled by policy (available updates must be downloaded and installed manually, so security fixes wait until someone checks)",
                    Some(false) =>
                        "enabled by policy (download and install timing can still be set by other policy)",
                    None => "unknown (no explicit policy value read)",
                }
            ),
            format!(
                "Restart pending: {}",
                match &self.restart_pending_reasons {
                    Some(reasons) if reasons.is_empty() =>
                        "no restart markers found".to_string(),
                    Some(reasons) => format!(
                        "yes ({})",
                        reasons
                            .iter()
                            .map(|r| restart_pending_label(r))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    None => "unknown".to_string(),
                }
            ),
            format!(
                "Windows uptime: {}",
                match self.uptime_seconds {
                    Some(s) => format!(
                        "{} since Windows started (includes sleep and hibernation, not awake time{})",
                        uptime_label(s),
                        if self.fast_startup_enabled == Some(true)
                            && self.hibernate_enabled == Some(true)
                        {
                            "; with Fast Startup on, Shut Down does not reset it, Restart does"
                        } else {
                            ""
                        }
                    ),
                    None => "unknown".to_string(),
                }
            ),
            format!(
                "Battery/Energy Saver now: {}",
                match (self.has_battery, self.energy_saver_on) {
                    (false, _) if self.machine_kind() == ChassisKind::Desktop =>
                        "not applicable (no battery)",
                    (_, Some(true)) =>
                        "on (Windows is saving energy now: expect a dimmer screen and held-back background work until it turns off)",
                    (_, Some(false)) => "off",
                    (_, None) => "unknown",
                }
            ),
            format!(
                "Displays in use: {}",
                display_count_label(self.display_count, self.has_battery)
            ),
            format!(
                "Remote Desktop incoming: {}",
                match self.remote_desktop_allowed {
                    Some(true) =>
                        "allowed (another device on a network that can reach this PC can try to sign in to it)",
                    Some(false) => "not allowed",
                    None => "unknown",
                }
            ),
            format!(
                "Memory commit: {}",
                memory_commit_label(
                    self.commit_used_bytes,
                    self.commit_limit_bytes,
                    self.commit_peak_bytes
                )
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
                "Hybrid graphics: browsers follow the Settings GPU choice (Smart by default: discrete in Maximum plugged in, integrated on battery), chat can use the integrated GPU in Efficient, and games stay on the discrete GPU."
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
    let mut sticks_with_channel = 0u32;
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
                    sticks_with_channel += 1;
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
    // Exact count only when every populated stick named its
    // channel: a partial locator set (one stick named, one silent)
    // used to present the named subset as the exact channel count.
    if info.ram_sticks > 0 && sticks_with_channel == info.ram_sticks {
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

/// Which part of the session a log line belongs to. The Live log
/// groups consecutive lines of one kind into a collapsible section,
/// so a 152-line verify readback is one summary row until opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogGroup {
    Session,
    Scan,
    Apply,
    Verify,
    Why,
    Manual,
}

impl LogGroup {
    pub fn label(self) -> &'static str {
        match self {
            LogGroup::Session => "Session",
            LogGroup::Scan => "Scan",
            LogGroup::Apply => "Apply steps",
            LogGroup::Verify => "Verify readback",
            LogGroup::Why => "Why each setting",
            LogGroup::Manual => "Manual steps",
        }
    }
    /// Long reference sections start collapsed; anything that reports
    /// what just happened starts open.
    pub fn starts_collapsed(self) -> bool {
        matches!(self, LogGroup::Verify | LogGroup::Why)
    }
}

/// One session-log line with its true severity.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    pub text: String,
    pub level: LogLevel,
    pub group: LogGroup,
    /// Seconds since the app started when the line was written.
    pub at_secs: u64,
    /// Monotonic identity, assigned by the app; survives the log cap
    /// draining old lines, unlike a Vec index.
    pub seq: u64,
}

impl LogLine {
    #[cfg(test)]
    pub fn new(text: String, level: LogLevel) -> LogLine {
        LogLine {
            text,
            level,
            group: LogGroup::Session,
            at_secs: 0,
            seq: 0,
        }
    }
    pub fn grouped(text: String, level: LogLevel, group: LogGroup) -> LogLine {
        LogLine {
            text,
            level,
            group,
            at_secs: 0,
            seq: 0,
        }
    }
}

/// Elapsed-time column for the Live log: `0:07`, `12:34`, `1:02:03`.
pub fn elapsed_label(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

/// Identity of a progress step for log coalescing: the trailing
/// counter (`Writing power values (57/152)`) is progress, not a new
/// step, so it must not mint a log line per value written.
pub fn progress_log_key(label: &str) -> &str {
    let trimmed = label.trim_end();
    if let Some(open) = trimmed.rfind(" (") {
        let tail = &trimmed[open + 2..];
        if tail.ends_with(')')
            && tail[..tail.len() - 1]
                .split_once('/')
                .map(|(a, b)| {
                    !a.is_empty()
                        && !b.is_empty()
                        && a.bytes().all(|c| c.is_ascii_digit())
                        && b.bytes().all(|c| c.is_ascii_digit())
                })
                .unwrap_or(false)
        {
            return &trimmed[..open];
        }
    }
    trimmed
}

/// One collapsible run of same-group log lines, in session order.
#[derive(Clone, Debug, PartialEq)]
pub struct LogSection {
    pub group: LogGroup,
    /// Index of the first line in the log.
    pub start: usize,
    pub len: usize,
    pub warnings: usize,
    pub errors: usize,
    /// One-line summary shown on the collapsed header.
    pub summary: String,
}

/// Group the log into consecutive same-group sections with honest
/// summaries. A verify section counts its own readback lines: all
/// ending in ` OK` reads `152/152 read back correct`; anything else
/// names how many differ, never a bare line count.
pub fn log_sections(log: &[LogLine]) -> Vec<LogSection> {
    let mut out: Vec<LogSection> = Vec::new();
    let mut i = 0;
    while i < log.len() {
        let group = log[i].group;
        let start = i;
        while i < log.len() && log[i].group == group {
            i += 1;
        }
        let lines = &log[start..i];
        let warnings = lines.iter().filter(|l| l.level == LogLevel::Warn).count();
        let errors = lines.iter().filter(|l| l.level == LogLevel::Error).count();
        let summary = match group {
            LogGroup::Verify => {
                // Classify like the table does: skipped/absent rows
                // are not mismatches and must not read as "differ".
                let texts: Vec<String> = lines.iter().map(|l| l.text.clone()).collect();
                let rows = verify_rows(&texts);
                let ok = rows.iter().filter(|r| r.ok == Some(true)).count();
                let differ = rows.iter().filter(|r| r.ok == Some(false)).count();
                let skipped = rows.iter().filter(|r| r.ok.is_none()).count();
                let mut s = format!("{ok}/{} read back correct", ok + differ);
                if differ > 0 {
                    s.push_str(&format!(", {differ} differ"));
                }
                if skipped > 0 {
                    s.push_str(&format!(", {skipped} skipped"));
                }
                s
            }
            LogGroup::Why => format!("{} settings explained", lines.len()),
            // Error/warning counts live on the header's right side;
            // repeating them in the summary said everything twice.
            _ => format!("{} lines", lines.len()),
        };
        out.push(LogSection {
            group,
            start,
            len: lines.len(),
            warnings,
            errors,
            summary,
        });
    }
    out
}

/// Split a report's manual lines into real manual actions and the
/// per-setting Why explanations. The Dashboard shows actions only;
/// Why lines live collapsed in the Live log until asked for.
pub fn split_manual(manual: &[String]) -> (Vec<&str>, usize) {
    let mut actions = Vec::new();
    let mut why = 0;
    for line in manual {
        if line.contains(": Why: ") {
            why += 1;
        } else {
            actions.push(line.as_str());
        }
    }
    (actions, why)
}

/// (errors, warnings, info) counts for the Diagnostics header.
pub fn problem_counts(problems: &[Problem]) -> (usize, usize, usize) {
    let mut counts = (0, 0, 0);
    for p in problems {
        match p.severity {
            Severity::Error => counts.0 += 1,
            Severity::Warn => counts.1 += 1,
            Severity::Info => counts.2 += 1,
        }
    }
    counts
}

/// Checks that positively reported healthy, for the collapsed
/// "no problem" summary. Only explicit good readings are listed;
/// an unknown state is never dressed up as a pass.
pub fn healthy_checks(hw: &Hardware) -> Vec<String> {
    let mut out = Vec::new();
    if hw.elevated {
        out.push("Running as administrator".into());
    }
    if hw.secure_boot == Some(true) {
        out.push("Secure Boot on".into());
    }
    if hw.uac_enabled == Some(true) && hw.uac_never_notify == Some(false) {
        out.push("User Account Control on".into());
    }
    if hw.firewall_off_profiles.as_deref() == Some(&[][..]) {
        out.push("Windows firewall on for every profile".into());
    }
    if hw.automatic_updates_disabled == Some(false) {
        out.push("Automatic Windows updates enabled".into());
    }
    if hw.remote_desktop_allowed == Some(false) {
        out.push("Remote Desktop incoming not allowed".into());
    }
    // Full hibernate only: enabled beside an unread or reduced
    // file type is not a healthy pass.
    if hw.hibernate_enabled == Some(true) && hw.hiberfile_reduced == Some(false) {
        out.push("Hibernate available".into());
    }
    if hw.delete_notify_policy_disabled == Some(false)
        && hw.ntfs_delete_notify_disabled == Some(false)
        && matches!(hw.storage, StorageKind::Nvme | StorageKind::Sata)
    {
        out.push("SSD TRIM on in Windows".into());
    }
    if hw.restart_pending_reasons.as_deref() == Some(&[][..]) {
        out.push("No restart pending".into());
    }
    if let Some(free) = hw.storage_free_bytes {
        if free >= 11 * 1024 * 1024 * 1024 {
            out.push(format!(
                "System drive free space healthy ({})",
                storage_free_label(free)
            ));
        }
    }
    if let Some(health) = hw.battery_health {
        if health >= 80 {
            out.push(format!("Battery health {health}%"));
        }
    }
    out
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
    // Worn-battery guardrail: health is full-charge capacity as a
    // share of design capacity, read from the battery driver. Below
    // 80% is noticeable wear (the summary already says so); below
    // 60% runtime is short enough to plan around, and below 40%
    // manufacturer guidance calls the battery significantly
    // degraded and due for replacement. Capacity alone cannot show
    // swelling, so the fix names the physical check instead of
    // claiming the number proves the battery safe or unsafe.
    // Portable machines only: a desktop battery reading is a UPS,
    // and an unread health value is never flagged.
    if kind.is_portable() && hw.has_battery {
        if let Some(h) = hw.battery_health.filter(|h| *h < 80) {
            let capacity = match (hw.battery_design_mwh, hw.battery_full_mwh) {
                (Some(d), Some(f)) => format!(" Full charge {f} mWh of {d} mWh design."),
                _ => String::new(),
            };
            let cycles = hw
                .battery_cycles
                .map(|c| format!(" {c} cycles."))
                .unwrap_or_default();
            let (severity, finding, fix) = if h < 40 {
                (
                    Severity::Warn,
                    format!(
                        "Battery health is {h}% of design capacity: significantly degraded, so unplugged time is a fraction of new and the low-battery warnings leave little real reserve."
                    ),
                    "Plan a manufacturer battery replacement and keep the machine plugged in for important work until then. Check the case, keyboard and trackpad: if anything bulges or lifts, stop using and charging it, do not press on it, and have the battery replaced professionally. This app cannot detect swelling from capacity numbers.",
                )
            } else if h < 60 {
                (
                    Severity::Warn,
                    format!(
                        "Battery health is {h}% of design capacity: worn, so unplugged time is well under half of new and a sudden drop can reach the critical hibernate with little warning."
                    ),
                    "Save work early on battery and price a manufacturer replacement if you rely on unplugged time. Check the case, keyboard and trackpad: if anything bulges or lifts, stop using and charging it, do not press on it, and have the battery replaced professionally. This app cannot detect swelling from capacity numbers.",
                )
            } else {
                (
                    Severity::Info,
                    format!(
                        "Battery health is {h}% of design capacity: noticeable wear, so expect shorter unplugged time than when new."
                    ),
                    "No action needed while the runtime still fits your use. If the case, keyboard or trackpad ever bulges or lifts, stop using and charging it and have the battery replaced professionally; capacity numbers cannot detect swelling.",
                )
            };
            push(
                severity,
                "Battery health",
                finding,
                format!("Battery driver full-charge capacity is {h}% of design capacity.{capacity}{cycles}"),
                fix,
            );
        }
    }
    // Charge-care guidance: lithium-ion cells kept at a high state
    // of charge lose capacity faster, and manufacturer smart
    // charging limits charge to about 80% when a machine stays
    // plugged in for prolonged periods. A single scan cannot prove
    // prolonged plugging, so this only names the current high
    // charge on AC and conditions the advice on living plugged
    // in. Read-only: there is no Windows charge-limit switch, the
    // control belongs to the maker app or firmware, and this app
    // never sets it. Portable only; a desktop battery is a UPS.
    if kind.is_portable() && hw.has_battery && hw.on_ac == Some(true) {
        if let Some(pct) = hw.battery_percent.filter(|p| (95..=100).contains(p)) {
            push(
                Severity::Info,
                "Battery care",
                format!(
                    "Battery is at {pct}% plugged in. If this machine lives plugged in, staying near full charge ages the battery faster than a lower charge limit."
                ),
                format!("Windows reports {pct}% charge on AC power in this scan; one scan cannot show how long it has sat there."),
                "If the maker app or firmware offers a charge limit or smart charging (often about 80%), turn it on for desk use and charge to 100% before travel; without one, let the battery drain below 50% regularly instead of topping up from near full. This app never sets a charge limit: Windows has no such switch, so the choice stays in the maker app or firmware.",
            );
        }
    }
    // Battery temperature: heat is the quiet wear factor, charging or
    // running hot ages lithium-ion cells permanently, and maker
    // charging ranges commonly end near 45 C with over-temperature
    // protection near 50 C on some models. Limits are model-specific,
    // so the tiers name attention, never a universal safe line, and
    // one scan cannot show sustained heat. Cold below freezing can
    // slow or block charging until the pack warms. Portable only,
    // unread stays unflagged, read-only: this app never changes
    // charging or cooling to chase a number.
    if kind.is_portable() && hw.has_battery {
        if let Some(t) = hw.battery_temperature_tenths_c {
            let label = battery_temperature_label(t);
            if t >= 500 {
                push(
                    Severity::Warn,
                    "Battery temperature",
                    format!(
                        "Battery is {label} in this scan, hot enough that some makers pause charging to protect it and sustained heat at this level ages the cells permanently."
                    ),
                    format!(
                        "Battery driver reports {label} at scan time; exact limits are model-specific and one scan cannot show how long it has been hot."
                    ),
                    "Stop heavy work, put the machine on a hard ventilated surface, check the vents are clear and let it cool, then re-scan. If it stays this hot in light use, charging keeps pausing, or the case, keyboard or trackpad bulges, stop charging and follow the maker service guidance. This app never changes charging or cooling.",
                );
            } else if t >= 450 {
                push(
                    Severity::Info,
                    "Battery temperature",
                    format!(
                        "Battery is {label} in this scan, near the top of many maker charging ranges; brief warmth under load is normal, staying here ages the battery faster."
                    ),
                    format!(
                        "Battery driver reports {label} at scan time; exact limits are model-specific and one scan cannot show sustained heat."
                    ),
                    "No action for a brief rise. If re-scans in light use stay this warm, clear the vents, use a hard ventilated surface and keep it out of sun or a hot car. This app never changes charging or cooling.",
                );
            } else if t < 0 {
                push(
                    Severity::Info,
                    "Battery temperature",
                    format!(
                        "Battery is {label} in this scan, below freezing; cold packs deliver less and charging can slow or wait until they warm."
                    ),
                    format!(
                        "Battery driver reports {label} at scan time; exact charging limits are model-specific."
                    ),
                    "Let the machine warm gradually to room temperature before heavy use or charging, never with a heater or hair dryer, and let condensation clear first if it came in from the cold. This app never changes charging.",
                );
            }
        }
    }
    if hw.hibernate_enabled == Some(false) {
        push(
            Severity::Warn,
            "Hibernate",
            "Hibernate is disabled in Windows, so hybrid sleep, the hibernate timer and the critical-battery hibernate cannot work.".into(),
            "HibernateEnabled is 0 under HKLM\\SYSTEM\\CurrentControlSet\\Control\\Power, which disables hibernate outright.".into(),
            "If you want those protections, run powercfg /hibernate on as administrator, then re-scan. This app does not switch it on for you: enabling hibernate creates the hibernation file and uses disk space, so that choice stays yours.",
        );
    }
    if hw.hiberfile_reduced == Some(true) && hw.hibernate_enabled != Some(false) {
        push(
            Severity::Warn,
            "Hibernate",
            "The hibernation file is the reduced type, which supports Fast Startup only, so hybrid sleep, the hibernate timer and the critical-battery hibernate cannot work even though hibernate looks enabled.".into(),
            "HiberFileType is 1 (reduced) under HKLM\\SYSTEM\\CurrentControlSet\\Control\\Power, with no custom HiberFileSizePercent of 40 or more that would make it a full file.".into(),
            "If you want those protections, run powercfg /hibernate /type full as administrator, then re-scan. This app does not switch it for you: a full hibernation file uses more disk space, so that choice stays yours.",
        );
    }
    if hw.power_throttling_off == Some(true) {
        push(
            Severity::Warn,
            "Power throttling",
            "Windows Power Throttling is turned off system-wide, so background work is not held to the most energy-efficient modes and Efficient on battery saves less than its settings suggest.".into(),
            "PowerThrottlingOff is 1 under HKLM\\SYSTEM\\CurrentControlSet\\Control\\Power\\PowerThrottling, the value behind the Turn off Power Throttling policy.".into(),
            "If you set this on purpose, ignore this. Otherwise set the Turn off Power Throttling policy to Not Configured (or remove the PowerThrottlingOff value), restart Windows, then re-scan. This app never writes that value in either mode: there is no proven foreground gain from forcing it off, and background saving is the point of Efficient.",
        );
    }
    // Low free space on the system volume: Windows checks space
    // before installing updates, and Microsoft puts a monthly
    // quality update at typically 2-3 GB or more and a feature
    // update at typically 6-11 GB or more, with extra space held
    // temporarily so the update can be removed. Tiers follow those
    // numbers: under 3 GB even a quality update may not install,
    // under 6 GB a feature update cannot start, under 11 GB it may
    // still prompt for more. Unread free space is never flagged,
    // and the fix is manual review only: this app never deletes
    // files or changes cleanup settings.
    if let Some(free) = hw.storage_free_bytes.filter(|b| *b < 11_000_000_000) {
        let label = storage_free_label(free);
        let (severity, finding) = if free < 3_000_000_000 {
            (
                Severity::Warn,
                format!(
                    "Only {label} free on the system drive: even a monthly quality or security update, which typically needs 2-3 GB or more, may not install, and Windows has little room for temporary files."
                ),
            )
        } else if free < 6_000_000_000 {
            (
                Severity::Warn,
                format!(
                    "Only {label} free on the system drive: monthly quality updates should still fit, but a feature update, which typically needs 6-11 GB or more, cannot start until space is freed."
                ),
            )
        } else {
            (
                Severity::Info,
                format!(
                    "{label} free on the system drive: enough for monthly quality updates, but a feature update, which typically needs 6-11 GB or more, may still ask for more space."
                ),
            )
        };
        push(
            severity,
            "Storage space",
            finding,
            format!(
                "Free bytes available to the caller on the system volume: {label} free{}.",
                match hw.storage_capacity_gb {
                    Some(gb) => format!(" of a {gb} GB system volume"),
                    None => String::new(),
                }
            ),
            "Open Settings > System > Storage > Cleanup recommendations and review each category before choosing Clean up, or move large personal files to another drive. Be careful with a Previous Windows installation entry: that space is held so the update can be removed, typically for 10 days. This app never deletes files or changes Storage Sense for you.",
        );
    }
    // Pending restart: Windows Update and component servicing
    // leave work that only finishes at the next restart, so a mode
    // applied now is measured against a half-updated baseline and
    // the restart can change drivers or settings under it. Those
    // markers warn. Pending file renames alone are weaker (an
    // installer queueing a file swap), so they are info only.
    // Unread markers and an empty marker list are never flagged,
    // applying is never blocked, and the fix is a manual restart:
    // this app never restarts Windows and never deletes markers.
    if let Some(reasons) = hw
        .restart_pending_reasons
        .as_ref()
        .filter(|r| !r.is_empty())
    {
        let strong = reasons
            .iter()
            .any(|r| r == "windows-update" || r == "component-servicing");
        let labels = reasons
            .iter()
            .map(|r| restart_pending_label(r))
            .collect::<Vec<_>>()
            .join(", ");
        push(
            if strong { Severity::Warn } else { Severity::Info },
            "Restart pending",
            if strong {
                "Windows has a restart pending, so updates or servicing work is only half finished; applying a mode now measures against that half-updated state, and the restart can change drivers or settings under the mode.".into()
            } else {
                "Windows has file rename operations queued for the next restart, usually from an installer replacing files that were in use.".into()
            },
            format!("Restart markers found: {labels}."),
            "Save your work and choose Restart (not Shut Down, which can skip the full cycle with Fast Startup on) when it suits you, then re-scan before applying a mode. Applying now is not blocked. This app never restarts Windows for you and never deletes restart markers; do not delete them by hand, because the pending work would be lost or left half done.",
        );
    }
    // Secure Boot reported off: startup software is not checked
    // against trusted signatures before Windows loads. Only an
    // explicit 0 warns; absent or unreadable (legacy boot or
    // unsupported firmware) stays unknown and is never flagged,
    // because this app cannot tell unsupported from off. The fix
    // is manual firmware steps only, with the recovery-key check
    // first: changing firmware security can ask for the
    // BitLocker or device encryption recovery key, and some
    // machines are off on purpose for another system or card.
    // This app never changes firmware or security settings, and
    // editing the reporting value enables nothing.
    if hw.secure_boot == Some(false) {
        push(
            Severity::Warn,
            "Secure Boot",
            "Windows reports Secure Boot off, so startup software is not checked against trusted signatures before Windows loads.".into(),
            "UEFISecureBootEnabled is 0 under HKLM\\SYSTEM\\CurrentControlSet\\Control\\SecureBoot\\State; 1 is the value Windows reports when Secure Boot is enabled. The value only reports firmware state.".into(),
            "If it is off on purpose for another system or hardware, ignore this. Otherwise first make sure you have your BitLocker or device encryption recovery key, then restart into the UEFI firmware settings (Windows Recovery advanced startup offers UEFI Firmware Settings on many PCs), turn Secure Boot on under Boot, Security or Authentication (menus vary by maker), save, and re-scan. If Windows will not start afterwards, return to the firmware settings, turn it back off, and follow the maker guidance. This app never changes firmware or security settings; do not edit the registry value, because that enables nothing.",
        );
    }
    // User Account Control off, or on with Never notify: apps
    // running as an administrator make system changes with no
    // approval prompt, so nothing separates a wanted installer
    // from a silent one. Only explicit values warn: EnableLUA 0
    // is UAC off entirely, and ConsentPromptBehaviorAdmin 0 with
    // EnableLUA 1 is the Never notify level that auto-approves
    // administrator elevation while standard-user requests are
    // denied; absent or unreadable values stay unknown and are
    // never flagged. The fix is manual only, with the
    // intentional cases named first (a managed or test machine),
    // because UAC is a security choice this app never changes:
    // neither value is ever written, and the EnableLUA change
    // needs a restart while the prompt level does not.
    if hw.uac_enabled == Some(false) {
        push(
            Severity::Warn,
            "User Account Control",
            "User Account Control is turned off entirely, so every program an administrator runs has full rights and no prompt asks before system changes.".into(),
            "EnableLUA is 0 under HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System, the value behind \"Run all administrators in Admin Approval Mode\"; 1 is the default that turns UAC on.".into(),
            "If this is off on purpose on a managed or test machine, ignore this. Otherwise search Windows for \"Change User Account Control settings\", move the slider to \"Notify me only when apps try to make changes to my computer (default)\", choose OK, then restart Windows, because turning UAC back on only takes effect after a restart, and re-scan. If it turns itself off again, a policy is holding it: set \"User Account Control: Run all administrators in Admin Approval Mode\" to Enabled in Local Security Policy (Pro, Enterprise and Education editions) or ask the administrator who manages this PC. This app never changes security settings for you.",
        );
    } else if hw.uac_enabled == Some(true) && hw.uac_never_notify == Some(true) {
        push(
            Severity::Warn,
            "User Account Control",
            "User Account Control is set to Never notify, so administrator elevation is approved without a prompt and no approval separates a wanted installer from a silent one.".into(),
            "ConsentPromptBehaviorAdmin is 0 (elevate without prompting) under HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System while EnableLUA is 1, so UAC is on but administrator prompts are auto-approved; 5 is the default prompting behaviour.".into(),
            "If Never notify is set on purpose on a managed or test machine, ignore this. Otherwise search Windows for \"Change User Account Control settings\", move the slider up from Never notify to \"Notify me only when apps try to make changes to my computer (default)\", choose OK, and re-scan; no restart is needed for the prompt level. If the slider returns to Never notify, a policy is holding it there, so ask the administrator who manages this PC. This app never changes security settings for you.",
        );
    }
    // Windows firewall profile explicitly off: unsolicited
    // network connections on that kind of network are not
    // filtered by Windows, the classic leftover from turning the
    // firewall off to test a blocked app and forgetting it. Only
    // an explicit EnableFirewall 0 warns, named per profile;
    // absent or unreadable profiles stay unknown and are never
    // flagged, and a profile that could not be read beside one
    // found off does not hide the proven one. The fix is manual
    // only, with the managed cases named first (another firewall
    // provider shown in Windows Security, a managed or test
    // machine, a policy holding it off), because the firewall is
    // a security choice this app never changes: no profile value
    // is ever written, and allowing the one blocked app is named
    // instead of leaving a whole profile off.
    if let Some(profiles) = hw.firewall_off_profiles.as_ref().filter(|p| !p.is_empty()) {
        let labels = profiles
            .iter()
            .map(|c| firewall_profile_label(c))
            .collect::<Vec<_>>()
            .join(", ");
        let nodes = profiles
            .iter()
            .map(|c| firewall_profile_node(c))
            .collect::<Vec<_>>()
            .join(", ");
        push(
            Severity::Warn,
            "Windows firewall",
            format!(
                "The Windows firewall is off for the {labels} profile{}, so unsolicited network connections on that kind of network are not filtered by Windows.",
                if profiles.len() == 1 { "" } else { "s" }
            ),
            format!("EnableFirewall is 0 under HKLM\\SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy for: {nodes} (StandardProfile is the private profile); 1 is the on value."),
            "If Windows Security shows another firewall provider managing this PC, or this is off on purpose on a managed or test machine, ignore this. Otherwise open Windows Security > Firewall & network protection, open each named profile and turn Microsoft Defender Firewall on, then re-scan; if one blocked app is the reason it was turned off, allow that app through the firewall instead of leaving a whole profile off. If the switch is greyed out or turns itself off again, a policy is holding it, so ask the administrator who manages this PC. This app never changes firewall or security settings; use Windows Security, not the registry values, to change it.",
        );
    }
    // Automatic Windows updates disabled by policy: available
    // updates must be downloaded and installed manually, so
    // security fixes wait until someone remembers to check, the
    // classic leftover from a tweak tool or a one-time pause
    // that became permanent. Only an explicit NoAutoUpdate 1
    // warns; 0 is the documented enabling value, and an absent
    // or unreadable value stays unknown and is never flagged,
    // because no policy value does not prove the Settings pause
    // state or another servicing route. The fix is manual only,
    // with the managed cases named first (updates delivered by
    // an administrator or another servicing route, a managed or
    // test machine, a deliberate manual routine), because update
    // policy is a security choice this app never changes: the
    // value is never written.
    if hw.automatic_updates_disabled == Some(true) {
        push(
            Severity::Warn,
            "Windows updates",
            "Automatic Windows updates are disabled by policy, so available updates, security fixes included, are not downloaded or installed until someone checks by hand.".into(),
            "NoAutoUpdate is 1 under HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU, the value behind the Configure Automatic Updates policy set to Disabled; 0 is the value that enables Automatic Updates.".into(),
            "If updates are delivered by an administrator or another servicing route, or this is a managed or test machine, or you deliberately update by hand on a routine, ignore this. Otherwise set Computer Configuration > Administrative Templates > Windows Components > Windows Update > Manage end user experience > Configure Automatic Updates to Not Configured in the Group Policy Editor (on older Windows the policy sits directly under Windows Update; editions without the editor need the NoAutoUpdate value removed or set to 0, which is likely how a tweak tool set it), then open Settings > Windows Update, check for updates and install what is offered, and re-scan. If the value returns, a policy is holding it, so ask the administrator who manages this PC. This app never changes update or security settings for you.",
        );
    }
    // Remote Desktop explicitly allowed: another device that
    // can reach this PC over a network can try to sign in to
    // it, the classic leftover from turning it on once for
    // help or a trip and forgetting it. Only the resolved
    // explicit allow warns (local fDenyTSConnections 0 with no
    // blocking policy); a local deny, a blocking policy and
    // every unread state stay unflagged. The fix is manual
    // only, with the intentional cases named first (managed,
    // work or test machine, remote access in real use),
    // because Remote Desktop is a security choice this app
    // never changes: neither value is ever written.
    if hw.remote_desktop_allowed == Some(true) {
        push(
            Severity::Warn,
            "Remote Desktop",
            "Incoming Remote Desktop connections are allowed, so another device on a network that can reach this PC can try to sign in to it.".into(),
            "fDenyTSConnections is 0 under HKLM\\SYSTEM\\CurrentControlSet\\Control\\Terminal Server (0 allows incoming Remote Desktop, 1 denies it) and no blocking policy value was read under HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows NT\\Terminal Services.".into(),
            "If Remote Desktop is in real use, or this is a managed, work or test machine, ignore this and keep a strong sign-in password on every account that can use it. Otherwise open Settings > System > Remote Desktop, turn Remote Desktop off, then re-scan. If the switch is greyed out or turns itself on again, a policy is holding it, so ask the administrator who manages this PC. This app never changes Remote Desktop or security settings; use Settings, not the registry values, to change it.",
        );
    }
    // TRIM/delete notifications explicitly off on a solid-state
    // system drive: Windows never tells the drive which blocks
    // deletes freed, so write performance decays as the drive
    // fills and garbage collection works blind. Only an explicit
    // 1 in the all-volumes policy value or the NTFS value warns,
    // and only when the system drive is a confirmed SSD (NVMe or
    // non-rotating SATA): on a hard disk or an unread drive kind
    // the same value is not called a problem, and absent values
    // stay unknown instead of claiming the Windows default. The
    // fix is manual only, with the intentional-off cases named
    // first (deleted-data recovery, a vendor or storage
    // procedure); this app never writes either value and never
    // runs fsutil.
    if matches!(hw.storage, StorageKind::Nvme | StorageKind::Sata)
        && (hw.delete_notify_policy_disabled == Some(true)
            || hw.ntfs_delete_notify_disabled == Some(true))
    {
        let evidence = match (
            hw.delete_notify_policy_disabled,
            hw.ntfs_delete_notify_disabled,
        ) {
            (Some(true), Some(true)) => "DisableDeleteNotification is 1 under HKLM\\SYSTEM\\CurrentControlSet\\Policies (all volumes) and NtfsDisableDeleteNotify is 1 under HKLM\\SYSTEM\\CurrentControlSet\\Control\\FileSystem (NTFS); 0 is the value that enables delete notifications.".to_string(),
            (Some(true), _) => "DisableDeleteNotification is 1 under HKLM\\SYSTEM\\CurrentControlSet\\Policies, which disables delete notifications for all volumes; 0 is the documented default that enables them.".to_string(),
            _ => "NtfsDisableDeleteNotify is 1 under HKLM\\SYSTEM\\CurrentControlSet\\Control\\FileSystem, the value behind fsutil behavior DisableDeleteNotify for NTFS; 0 allows TRIM operations to be sent to the storage device.".to_string(),
        };
        push(
            Severity::Warn,
            "Storage TRIM",
            "Windows delete notifications (TRIM) are turned off, so the solid-state system drive is never told which blocks file deletes freed and write speed decays as it fills.".into(),
            evidence,
            "If this is off on purpose for deleted-data recovery or a vendor or storage procedure, ignore this. Otherwise open Command Prompt as administrator, run fsutil behavior set DisableDeleteNotify 0, then fsutil behavior query DisableDeleteNotify and confirm the NTFS result is 0; no restart is needed. If the query still shows 1, a policy is holding it off: set Computer Configuration > Administrative Templates > System > Filesystem > Disable delete notifications on all volumes to Not Configured (or ask the administrator who set it), then re-scan. This app never changes either value and never runs fsutil for you.",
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
                "It does not drive a display and has no counter instances right now; passive counters never wake it.".into(),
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
    // Problems first, worst first: errors, then warnings, then info.
    // Stable, so checks keep their own order inside one severity.
    out.sort_by_key(|p| match p.severity {
        Severity::Error => 0,
        Severity::Warn => 1,
        Severity::Info => 2,
    });
    out
}

/// Diagnostic report: detected hardware, intended vs actual values, every
/// step with its result, backup/rollback state and support notes, in one
/// plain-text block that can be copied or exported as-is.
#[cfg(test)]
pub fn diagnostic(
    hw: &Hardware,
    cfg: &Config,
    report: Option<&Report>,
    sensors: Option<&Sensors>,
    log: &[LogLine],
    generated_at: &str,
) -> String {
    diagnostic_full(hw, cfg, report, sensors, log, generated_at, false, 0)
}

/// Full diagnostic report. `config_unsaved` labels the config section
/// when it shows Settings edits that are not saved or applied yet,
/// and `log_omitted` names how many earlier session-log lines the
/// in-memory cap already dropped, so a truncated log never reads as
/// the whole session.
#[allow(clippy::too_many_arguments)]
pub fn diagnostic_full(
    hw: &Hardware,
    cfg: &Config,
    report: Option<&Report>,
    sensors: Option<&Sensors>,
    log: &[LogLine],
    generated_at: &str,
    config_unsaved: bool,
    log_omitted: usize,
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
    // Same sensors the Diagnostics page used, so the exported
    // report can never disagree with the page it was copied from.
    let problems = diagnose(hw, cfg, report, sensors, log);
    let (errors, warnings, info) = problem_counts(&problems);
    out.push_str(&format!(
        "\n## Problems found ({errors} errors, {warnings} warnings, {info} info)\n"
    ));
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
        "\n## Config in use ({}{})\n",
        config_file_name(),
        if config_unsaved {
            ", with unsaved Settings edits"
        } else {
            ""
        }
    ));
    if config_unsaved {
        out.push_str(
            "Unsaved edits are shown below; they are not saved to the file or applied yet.\n",
        );
    }
    out.push_str("```toml\n");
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
        // Matching lines collapse to the count above; only lines
        // that differ are listed, so the report stays readable and
        // nothing that matters is hidden.
        let mut matching = 0usize;
        for v in &r.verify {
            if v.ends_with(" OK") {
                matching += 1;
            } else {
                out.push_str(&format!("- {v}\n"));
            }
        }
        if matching > 0 {
            out.push_str(&format!(
                "- ({matching} matching readback lines collapsed; full detail is in the Live log Verify section)\n"
            ));
        }
        out.push_str("\n### Manual checks\n");
        if r.manual.is_empty() {
            out.push_str("- none\n");
        }
        let mut why = 0usize;
        for m in &r.manual {
            if m.contains(": Why: ") {
                why += 1;
            } else {
                out.push_str(&format!("- {m}\n"));
            }
        }
        if why > 0 {
            out.push_str(&format!(
                "- ({why} per-setting explanations collapsed; full text is in the Live log Why section)\n"
            ));
        }
    } else {
        out.push_str("\n## Last apply\nNo mode has been applied in this session.\n");
    }
    out.push_str("\n## Session log (grouped)\n");
    if log_omitted > 0 {
        out.push_str(&format!(
            "- ({log_omitted} earlier session log line(s) omitted; only the newest {} are kept)\n",
            log.len()
        ));
    }
    if log.is_empty() {
        out.push_str("- empty\n");
    }
    for section in log_sections(log) {
        out.push_str(&format!(
            "\n### {} - {}\n",
            section.group.label(),
            section.summary
        ));
        if section.group.starts_collapsed() {
            // Reference detail: mismatches and warnings/errors are
            // still listed; the matching bulk is the summary above,
            // with its omitted count named, never silently dropped.
            let mut listed = 0usize;
            for line in &log[section.start..section.start + section.len] {
                if line.level == LogLevel::Warn
                    || line.level == LogLevel::Error
                    || (section.group == LogGroup::Verify && !line.text.ends_with(" OK"))
                {
                    listed += 1;
                    out.push_str(&format!(
                        "- [{}] {}\n",
                        elapsed_label(line.at_secs),
                        line.text
                    ));
                }
            }
            if section.len > listed {
                out.push_str(&format!(
                    "- ({} matching line(s) in this section omitted)\n",
                    section.len - listed
                ));
            }
        } else {
            for line in &log[section.start..section.start + section.len] {
                out.push_str(&format!(
                    "- [{}] {}\n",
                    elapsed_label(line.at_secs),
                    line.text
                ));
            }
        }
    }
    out.push_str("\n## Notes for support\n");
    out.push_str(&format!("- Power values are written with the Windows powrprof API (PowerWriteAC/DCValueIndex) to a fresh plan derived from Balanced, named {} Maximum / {} Efficient. Balanced-derived plans are used because they activate reliably on Modern Standby machines. Writes take effect when the plan is re-activated with PowerSetActiveScheme.\n", APP_NAME, APP_NAME));
    out.push_str("- The Windows 11 Power Mode setting (Best Performance / Best Efficiency) is set through PowerSetUserConfiguredAC/DCPowerMode where available. Processor settings are mirrored into the matching overlay scheme after its previous values are snapshotted, so rollback can restore them; a mirror that does not read back is reported as a failure.\n");
    out.push_str("- Class-1 (P-core) settings that are absent on non-hybrid CPUs are skipped, not failures.\n");
    out.push_str(
        "- Registry failures under HKLM usually mean the app was not running as administrator.\n",
    );
    out.push_str("- This app is standalone: it calls no other app or tool. The vendor profile and fan settings are manual steps; fan boost stays off in both modes.\n");
    out.push_str("- GPU load comes from the passive Windows GPU Engine performance counters, split per adapter. Reading them never opens or wakes a sleeping discrete GPU, and no external GPU tool is used.\n");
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
/// a sleeping discrete GPU is never woken to fill these in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sensors {
    pub battery_percent: Option<u32>,
    pub on_ac: Option<bool>,
    /// Battery discharge power in watts, battery driver only, on battery.
    pub discharge_watts: Option<f32>,
    /// Battery charge power in watts, battery driver only, plugged in
    /// and charging. None when the battery reports no charge rate.
    pub charge_watts: Option<f32>,
    /// Total CPU load percent from Windows system times (idle vs kernel +
    /// user deltas). Safe on every machine class; never touches a GPU.
    pub cpu_load_percent: Option<f32>,
    /// Busiest GPU engine load percent across adapters, from the passive
    /// Windows GPU Engine PDH counters (Task Manager's source). PDH reads
    /// dxgkrnl accounting only: no vendor library, no device open, so a
    /// sleeping discrete GPU is never woken to fill this in. A sleeping
    /// adapter simply has no counter instances.
    pub gpu_load_percent: Option<f32>,
    /// Load of the adapter(s) driving a display (integrated on hybrid).
    pub gpu_display_percent: Option<f32>,
    /// Load of adapter(s) not driving a display. This is a display-
    /// attachment split, not an identity: on a mux laptop the discrete
    /// GPU drives the display and this slot is the integrated one.
    /// `gpu_split_presentation` maps slots to identities honestly.
    /// None = no instances or split unknown, shown as a dash.
    pub gpu_other_percent: Option<f32>,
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
    // Active needs evidence about THIS adapter: it drives a display,
    // or its own identity slot has a load reading. The busiest load
    // across adapters is not evidence: integrated load used to call
    // a sleeping discrete GPU Active.
    let (discrete_load, _, _) = gpu_split_presentation(gpus, display_gpus, sensors);
    if gpu_drives_display(&featured, display_gpus) || discrete_load.is_some() {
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

/// May the app read Windows GPU engine counters? Yes on every chassis
/// with a real GPU: the PDH GPU Engine counters are passive dxgkrnl
/// accounting (the same source Task Manager shows for both adapters on
/// a hybrid laptop). Reading them opens no device and calls no vendor
/// library (NVML/ADL are what wake a sleeping dGPU), and a sleeping
/// adapter has no instances, so it stays asleep and reads as absent.
/// The old desktop-only gate meant a hybrid laptop never counted its
/// discrete GPU in game at all.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn gpu_load_poll_allowed(kind: ChassisKind, gpus: &[String], display_gpus: &[String]) -> bool {
    let _ = (kind, display_gpus);
    !real_gpus(gpus).is_empty()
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

/// (display-adapter, other-adapter, busiest) GPU loads.
pub type GpuLoads = (Option<f32>, Option<f32>, Option<f32>);

/// Split instance loads by display attachment. `display_luids` is
/// None when the display query failed or named no adapter: then the
/// split is unknown (both slots None) and only the busiest load is
/// reported, instead of dumping every adapter into the non-display
/// slot and calling it discrete. An instance whose LUID does not
/// parse likewise counts toward busiest only.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn gpu_loads_from_instances(
    instances: &[(String, f64)],
    display_luids: Option<&[(i32, u32)]>,
) -> GpuLoads {
    type EngineSums = Vec<((Option<(i32, u32)>, String), f64)>;
    let mut by_adapter_engine: EngineSums = Vec::new();
    for (name, value) in instances {
        if !value.is_finite() || *value < 0.0 {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let luid = lower.split("luid_").nth(1).and_then(|rest| {
            let mut parts = rest.split('_');
            let hi = parts.next()?.strip_prefix("0x")?;
            let lo = parts.next()?.strip_prefix("0x")?;
            Some((
                i32::from_str_radix(hi, 16).ok()?,
                u32::from_str_radix(lo, 16).ok()?,
            ))
        });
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
    let (mut display, mut other, mut unassigned) = (None::<f64>, None::<f64>, None::<f64>);
    for ((luid, _), sum) in by_adapter_engine {
        let slot = match (luid, display_luids) {
            (Some(l), Some(known)) if known.contains(&l) => &mut display,
            (Some(_), Some(_)) => &mut other,
            // Unknown display set or unparseable LUID: busiest only,
            // never an invented split.
            _ => &mut unassigned,
        };
        *slot = Some(slot.map_or(sum, |a: f64| a.max(sum)));
    }
    let clamp = |v: Option<f64>| v.map(|x| x.clamp(0.0, 100.0) as f32);
    let busiest = [display, other, unassigned]
        .into_iter()
        .flatten()
        .reduce(f64::max);
    (clamp(display), clamp(other), clamp(busiest))
}

/// Map the display-attachment load split to adapter identities:
/// (discrete load, integrated load, split known). The split is only
/// known when exactly one of the discrete/integrated pair drives a
/// display; both driving (external monitor) or neither identified
/// means the slots cannot be named, so both loads stay None and the
/// caller shows the busiest load or a dash instead of a wrong label.
pub fn gpu_split_presentation(
    gpus: &[String],
    display_gpus: &[String],
    sensors: &Sensors,
) -> (Option<f32>, Option<f32>, bool) {
    let real = real_gpus(gpus);
    let discrete = real.iter().find(|g| is_discrete_gpu(g));
    let integrated = real.iter().find(|g| is_integrated_gpu(g));
    let (Some(discrete), Some(integrated)) = (discrete, integrated) else {
        return (None, None, false);
    };
    match (
        gpu_drives_display(discrete, display_gpus),
        gpu_drives_display(integrated, display_gpus),
    ) {
        // Classic hybrid: integrated drives, discrete is the other slot.
        (false, true) => (sensors.gpu_other_percent, sensors.gpu_display_percent, true),
        // Mux / discrete-driving: slots swap identities.
        (true, false) => (sensors.gpu_display_percent, sensors.gpu_other_percent, true),
        _ => (None, None, false),
    }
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

/// Estimated battery runtime in minutes at the current discharge rate:
/// remaining energy (full-charge capacity x charge percent) divided by
/// the measured discharge watts. This is the same kind of approximate
/// figure Windows reports as seconds of battery life remaining, and it
/// moves with load, brightness and radios, so callers must label it as
/// an estimate at the current drain, never a promise. Returns None
/// when any input is missing or implausible (no percent, no full-charge
/// capacity, a near-zero or absurd drain, or a result over 48 hours),
/// Plain label for free system-volume space, decimal GB to match the
/// capacity the scan already reports: "420 GB", "8.5 GB", "0.4 GB".
/// One decimal below 20 GB, where the update thresholds live, so a
/// value just under a threshold never rounds up across it in text.
pub fn storage_free_label(bytes: u64) -> String {
    let gb = bytes as f64 / 1_000_000_000.0;
    if gb < 20.0 {
        // Truncate, never round: 2.99 GB must read 2.9, not 3.0.
        format!("{:.1} GB", (gb * 10.0).trunc() / 10.0)
    } else {
        format!("{} GB", gb.trunc() as u64)
    }
}

/// Battery percent from the raw SYSTEM_POWER_STATUS byte: 0-100 is
/// a reading, 255 is Windows' unknown sentinel, and 101-254 is not
/// a percent at all. Clamping those to 100 invented a full battery.
pub fn battery_percent_from_raw(raw: u8) -> Option<u32> {
    (raw <= 100).then_some(raw as u32)
}

/// One pack's rate reading as (discharge watts, charge watts) from
/// the battery driver: rate is mW, negative discharging, positive
/// charging, and the power-state flag must agree with the sign.
/// Implausible magnitudes (past 1000 W, including the i32::MIN
/// placeholder whose negation overflows) stay unknown at the reader,
/// so no downstream gauge or estimate ever sees them.
pub fn battery_rate_from_raw(
    rate_mw: i32,
    discharging: bool,
    charging: bool,
) -> (Option<f32>, Option<f32>) {
    let magnitude = rate_mw.checked_abs().filter(|m| *m <= 1_000_000);
    match magnitude {
        Some(m) if discharging && rate_mw < 0 => (Some(m as f32 / 1000.0), None),
        Some(m) if charging && rate_mw > 0 => (None, Some(m as f32 / 1000.0)),
        _ => (None, None),
    }
}

/// One battery pack's detail reading. Capacities are None when the
/// pack uses relative units or could not be read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BatteryPack {
    pub design_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub cycles: Option<u32>,
    pub temperature_tenths_c: Option<i32>,
}

/// Aggregate detail across every pack: capacities sum (the percent
/// Windows reports is over all packs, so a first-pack capacity made
/// runtime estimates wrong on dual-battery machines), health is
/// summed full over summed design, cycles are the highest pack
/// count, temperature the hottest pack. If any pack's capacities
/// could not be read, the totals stay unknown instead of presenting
/// a partial sum as the whole.
pub fn aggregate_battery_packs(packs: &[BatteryPack]) -> BatteryPack {
    let mut out = BatteryPack {
        cycles: packs.iter().filter_map(|p| p.cycles).max(),
        temperature_tenths_c: packs.iter().filter_map(|p| p.temperature_tenths_c).max(),
        ..Default::default()
    };
    if !packs.is_empty()
        && packs
            .iter()
            .all(|p| p.design_mwh.is_some() && p.full_mwh.is_some())
    {
        let design: u64 = packs.iter().map(|p| p.design_mwh.unwrap() as u64).sum();
        let full: u64 = packs.iter().map(|p| p.full_mwh.unwrap() as u64).sum();
        if design > 0 && design <= 1_000_000 && full > 0 && full <= 1_000_000 {
            out.design_mwh = Some(design as u32);
            out.full_mwh = Some(full as u32);
        }
    }
    out
}

/// Health percent from aggregated capacities, capped at 100.
pub fn battery_health_percent(pack: &BatteryPack) -> Option<u32> {
    let (design, full) = (pack.design_mwh?, pack.full_mwh?);
    if design == 0 {
        return None;
    }
    Some(((full as u64 * 100) / design as u64).min(100) as u32)
}

/// Sum per-pack rates into (discharge, charge) watts. A pack that
/// reported a status but no usable rate makes the total partial, so
/// that direction stays unknown; an idle pack (no flag, zero rate)
/// contributes nothing and does not poison the sum.
pub fn aggregate_battery_rates(
    packs: &[(Option<f32>, Option<f32>, bool)],
) -> (Option<f32>, Option<f32>) {
    // (discharge, charge, status_readable)
    let (mut discharge, mut charge) = (0.0f32, 0.0f32);
    let (mut any_discharge, mut any_charge, mut incomplete) = (false, false, false);
    for (d, c, readable) in packs {
        if !readable {
            incomplete = true;
            continue;
        }
        if let Some(w) = d {
            discharge += w;
            any_discharge = true;
        }
        if let Some(w) = c {
            charge += w;
            any_charge = true;
        }
        // Readable with neither direction is an idle pack.
    }
    if incomplete {
        return (None, None);
    }
    (
        any_discharge.then_some(discharge),
        any_charge.then_some(charge),
    )
}

/// Battery temperature from the driver value, tenths of a degree
/// Kelvin, as tenths of a degree Celsius. Implausible answers (zero,
/// or outside -20 to 80 C) stay unknown: some firmware reports a
/// placeholder instead of a sensor, and a fake reading is worse than
/// none.
pub fn battery_temperature_tenths_c(tenths_kelvin: u32) -> Option<i32> {
    let tenths_c = tenths_kelvin as i64 - 2732;
    (-200..=800).contains(&tenths_c).then_some(tenths_c as i32)
}

/// Plain label for a battery temperature: "31.5 °C", "-2.0 °C".
pub fn battery_temperature_label(tenths_c: i32) -> String {
    format!("{:.1} °C", tenths_c as f64 / 10.0)
}

/// instead of inventing a number. Rounded to the nearest 5 minutes:
/// the inputs do not support minute precision.
pub fn battery_runtime_minutes(
    percent: Option<u32>,
    full_mwh: Option<u32>,
    discharge_watts: Option<f32>,
) -> Option<u32> {
    let percent = percent.filter(|p| (1..=100).contains(p))?;
    // 1 Wh to 300 Wh covers handhelds through large laptop packs and
    // excludes placeholder capacities some firmware reports.
    let full_mwh = full_mwh.filter(|f| (1_000..=300_000).contains(f))?;
    let watts = discharge_watts.filter(|w| w.is_finite() && (0.5..=200.0).contains(w))?;
    let remaining_wh = full_mwh as f64 / 1000.0 * percent as f64 / 100.0;
    let minutes = remaining_wh / watts as f64 * 60.0;
    if !minutes.is_finite() || minutes < 1.0 || minutes > 48.0 * 60.0 {
        return None;
    }
    let rounded = (minutes / 5.0).round() * 5.0;
    Some((rounded as u32).max(5))
}

/// Plain label for a runtime estimate, for example "about 3 h 20 min
/// left at current drain" or "about 45 min left at current drain".
pub fn battery_runtime_label(minutes: u32) -> String {
    if minutes >= 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        if m == 0 {
            format!("about {h} h left at current drain")
        } else {
            format!("about {h} h {m} min left at current drain")
        }
    } else {
        format!("about {minutes} min left at current drain")
    }
}

/// Short runtime label for the one-line dashboard gauge sub-text,
/// which elides at narrow widths: "~4 h left" / "~3 h 20 min left" /
/// "~45 min left". The tilde carries the estimate honesty in the
/// space available; scan and report use the full label.
pub fn battery_runtime_short_label(minutes: u32) -> String {
    if minutes >= 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        if m == 0 {
            format!("~{h} h left")
        } else {
            format!("~{h} h {m} min left")
        }
    } else {
        format!("~{minutes} min left")
    }
}

/// Estimated minutes to a full charge at the current charge rate:
/// missing energy (full-charge capacity times the unfilled share)
/// over measured charge watts. None when percent, capacity or rate
/// is missing or implausible, and at 100% where there is nothing to
/// fill, instead of inventing a number. Rounded to the nearest
/// 5 minutes: the inputs do not support minute precision, and the
/// rate itself usually eases as the battery nears full, so the
/// label always says "at current charge rate".
pub fn battery_charge_minutes(
    percent: Option<u32>,
    full_mwh: Option<u32>,
    charge_watts: Option<f32>,
) -> Option<u32> {
    let percent = percent.filter(|p| *p < 100)?;
    // Same capacity bounds as the runtime estimate.
    let full_mwh = full_mwh.filter(|f| (1_000..=300_000).contains(f))?;
    // 0.5 W trickle to 300 W fast charge; outside that the rate is a
    // placeholder, not a measurement.
    let watts = charge_watts.filter(|w| w.is_finite() && (0.5..=300.0).contains(w))?;
    let missing_wh = full_mwh as f64 / 1000.0 * (100 - percent) as f64 / 100.0;
    let minutes = missing_wh / watts as f64 * 60.0;
    if !minutes.is_finite() || minutes < 1.0 || minutes > 24.0 * 60.0 {
        return None;
    }
    let rounded = (minutes / 5.0).round() * 5.0;
    Some((rounded as u32).max(5))
}

/// Plain label for a charge estimate, for example "about 1 h 20 min
/// to full at current charge rate" or "about 35 min to full at
/// current charge rate".
pub fn battery_charge_label(minutes: u32) -> String {
    if minutes >= 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        if m == 0 {
            format!("about {h} h to full at current charge rate")
        } else {
            format!("about {h} h {m} min to full at current charge rate")
        }
    } else {
        format!("about {minutes} min to full at current charge rate")
    }
}

/// Short charge label for the one-line dashboard gauge sub-text:
/// "~1 h 20 min to full" / "~35 min to full".
pub fn battery_charge_short_label(minutes: u32) -> String {
    if minutes >= 60 {
        let (h, m) = (minutes / 60, minutes % 60);
        if m == 0 {
            format!("~{h} h to full")
        } else {
            format!("~{h} h {m} min to full")
        }
    } else {
        format!("~{minutes} min to full")
    }
}

/// Fraction 0..1 for a stat bar. NaN, infinity and out-of-range inputs
/// clamp instead of painting garbage.
pub fn gauge_fraction(value: f32, lo: f32, hi: f32) -> f32 {
    if !value.is_finite() || !lo.is_finite() || !hi.is_finite() || hi <= lo {
        return 0.0;
    }
    ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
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

/// Largest value the graph will actually draw in the window ending
/// at `now`, including the interpolated left-edge point. The axis
/// used to consider in-window samples only, so a high pre-window
/// sample entering at the left edge was clipped flat at the top.
pub fn graph_window_max(buffer: &SampleBuffer, now: f64, window_secs: f64) -> f32 {
    if !now.is_finite() || window_secs <= 0.0 {
        return 0.0;
    }
    let start = now - window_secs;
    let mut max = 0.0f32;
    let mut prev: Option<(f64, f32)> = None;
    for &(t, v) in &buffer.points {
        if t < start {
            prev = Some((t, v));
            continue;
        }
        if t > now {
            break;
        }
        if let Some((pt, pv)) = prev.take() {
            if t > pt {
                let f = ((start - pt) / (t - pt)).clamp(0.0, 1.0) as f32;
                max = max.max(pv + (v - pv) * f);
            }
        }
        max = max.max(v);
    }
    if max.is_finite() {
        max.max(0.0)
    } else {
        0.0
    }
}

/// Build normalized graph points for the fixed window ending at `now`:
/// x in 0..1 across the window, y as value/axis-top. The newest real
/// value is held to the right edge (a sample is an interval average, so
/// holding it until the next sample is honest), and a point just before
/// the window start is interpolated at the left edge so the line enters
/// cleanly instead of starting mid-air. Returns empty when there is
/// nothing real to draw.
/// Hold limit follows the sample cadence: Low speed samples every
/// 4 s, so a 1 s hold left the line short of the Now edge most of
/// each cycle. A stalled poll still stops holding past the limit.
pub fn graph_points_hold(
    buffer: &SampleBuffer,
    now: f64,
    window_secs: f64,
    axis_hi: f32,
    hold_secs: f64,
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
        if lt < now && now - lt <= hold_secs {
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
    } else if r == "absent on this system, skipped" {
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

    pub fn last_point(&self) -> Option<(f64, f32)> {
        self.points.last().copied()
    }
}

/// The brightness to set on the live panel for the power source in
/// use. Unknown source keeps the mode's headline value (Maximum
/// plugged in, Efficient on battery) rather than guessing.
/// Both live panel levels for a mode: (AC, DC). The driver payload
/// sets both policies at once, so passing one level for both
/// defeated the battery bound on unplug and dimmed AC after a
/// battery apply.
pub fn brightness_pair(mode: Mode, cfg: &Config) -> (u32, u32) {
    match mode {
        Mode::Maximum => (cfg.maximum_brightness, cfg.maximum_brightness_battery),
        Mode::Efficient => (cfg.efficient_brightness_plugged, cfg.efficient_brightness),
    }
}

pub fn live_brightness(mode: Mode, cfg: &Config, on_ac: Option<bool>) -> u32 {
    match (mode, on_ac) {
        (Mode::Maximum, Some(false)) => cfg.maximum_brightness_battery,
        (Mode::Maximum, _) => cfg.maximum_brightness,
        (Mode::Efficient, Some(true)) => cfg.efficient_brightness_plugged,
        (Mode::Efficient, _) => cfg.efficient_brightness,
    }
}

/// Headline + honest summary for the hero, derived from mode, chassis and
/// config. Desktop Efficient never claims battery savings.
/// The four why-lines on a dashboard Mode Card. Every line is derived from
/// the real `power_settings` table and this panel's chosen refresh rate:
/// boost/EPP per power source, parking, Energy Saver, fans automatic.
/// A desktop never gets a battery line; a portable never gets an AC-only
/// claim dressed up as the whole story.
pub fn mode_card_lines(
    mode: Mode,
    desktop: bool,
    hybrid: bool,
    hz: Option<u32>,
    cfg: &Config,
) -> [String; 4] {
    match mode {
        Mode::Maximum => [
            "Boost aggressive, EPP 0 on AC".into(),
            "No core parking on AC, devices full power".into(),
            match (hz, cfg.maximum_standby_minutes) {
                (Some(h), 0) => format!("{h} Hz, never sleep on AC"),
                (Some(h), m) => format!("{h} Hz, sleep after {m} min on AC"),
                (None, 0) => "Panel refresh, never sleep on AC".into(),
                (None, m) => format!("Panel refresh, sleep after {m} min on AC"),
            },
            "Fans automatic, never forced".into(),
        ],
        Mode::Efficient if desktop => [
            "Boost enabled, EPP 50 on AC".into(),
            match hz {
                Some(h) => format!("Idle cores park, screen {h} Hz"),
                None => "Idle cores park, lower refresh".into(),
            },
            "Devices save power, sleep timers on".into(),
            "Quiet, not crippled, fans automatic".into(),
        ],
        Mode::Efficient => [
            "Boost off on battery, EPP 75".into(),
            match (hybrid, hz) {
                (true, Some(h)) => format!("P-cores park first, screen {h} Hz"),
                (true, None) => "P-cores park first, lower refresh".into(),
                (false, Some(h)) => format!("Idle cores park, screen {h} Hz"),
                (false, None) => "Idle cores park, lower refresh".into(),
            },
            format!(
                "Energy Saver from {}% battery",
                cfg.efficient_energy_saver_percent
            ),
            "Quiet, not crippled on AC".into(),
        ],
    }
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
            "Full boost AC, bounded DC".into()
        } else {
            "Boost on AC, off on battery".into()
        },
        true,
    ));
    rows.push(plan_row(
        "Core parking",
        if max {
            "Awake AC, park on battery".into()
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
        let (bright_ac, bright_dc) = if max {
            (cfg.maximum_brightness, cfg.maximum_brightness_battery)
        } else {
            (cfg.efficient_brightness_plugged, cfg.efficient_brightness)
        };
        rows.push(plan_row(
            "Brightness",
            format!("{bright_ac}% plugged in, {bright_dc}% battery"),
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
        rows.push(plan_row(
            "Battery warning",
            "No battery on desktop".into(),
            false,
        ));
    } else {
        rows.push(plan_row(
            "Lid",
            if max {
                "Lid: docked AC only, sleeps DC".into()
            } else {
                "Lid close sleeps".into()
            },
            true,
        ));
        rows.push(plan_row(
            "Energy Saver",
            if max {
                format!("Guard from {}% battery", cfg.maximum_energy_saver_percent)
            } else {
                format!(
                    "From {}% battery, never AC",
                    cfg.efficient_energy_saver_percent
                )
            },
            true,
        ));
        rows.push(plan_row(
            "Battery warning",
            format!(
                "Warns at {}%, hibernates at 5%",
                cfg.low_battery_warning_percent
            ),
            true,
        ));
        if !max {
            rows.push(plan_row(
                "Idle dim",
                format!(
                    "Dims to {}% on battery",
                    cfg.efficient_dimmed_brightness_percent
                        .min(cfg.efficient_brightness.saturating_sub(5).max(10))
                ),
                true,
            ));
        }
    }
    rows.push(plan_row(
        "Sleep timers",
        if max {
            // 0 = never, the default; a chosen timer is named plainly.
            let sleep = if cfg.maximum_standby_minutes == 0 {
                "never".to_string()
            } else {
                format!("{} min", cfg.maximum_standby_minutes)
            };
            let screen = if cfg.maximum_monitor_minutes == 0 {
                "never".to_string()
            } else {
                format!("{} min", cfg.maximum_monitor_minutes)
            };
            if cfg.maximum_standby_minutes == 0 && cfg.maximum_monitor_minutes == 0 {
                format!(
                    "Never AC, sleep {} screen {} DC",
                    cfg.maximum_standby_battery_minutes, cfg.maximum_monitor_battery_minutes
                )
            } else {
                // Eight words at most, like every plan note.
                format!(
                    "Sleep {sleep}/{}, screen {screen}/{} min",
                    cfg.maximum_standby_battery_minutes, cfg.maximum_monitor_battery_minutes
                )
            }
        } else {
            format!(
                "Sleep {}/{} min, screen {}/{}, hibernate follows",
                cfg.efficient_standby_plugged_minutes,
                cfg.efficient_standby_minutes,
                cfg.efficient_monitor_plugged_minutes,
                cfg.efficient_monitor_minutes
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
        rows.push(plan_row("Startup apps", "Useful on, junk off".into(), true));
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
            "Full speed AC, moderate DC".into()
        } else {
            "Moderate saving, never maximum".into()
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

/// How often the dashboard takes a live reading, as the user picked it.
/// Same shape as the Windows Task Manager update speed (Normal once a
/// second, Low every 4 seconds, Paused not at all), minus High: half-
/// second samples buy nothing for discharge or CPU load here and only
/// double the wake-ups. Low and Paused are the honest way to make the
/// dashboard cost less; Paused freezes the last readings and the graph
/// says so instead of presenting them as live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveUpdateSpeed {
    Normal,
    Low,
    Paused,
}

impl LiveUpdateSpeed {
    pub const ALL: [LiveUpdateSpeed; 3] = [
        LiveUpdateSpeed::Normal,
        LiveUpdateSpeed::Low,
        LiveUpdateSpeed::Paused,
    ];

    pub fn title(self) -> &'static str {
        match self {
            LiveUpdateSpeed::Normal => "Normal",
            LiveUpdateSpeed::Low => "Low",
            LiveUpdateSpeed::Paused => "Paused",
        }
    }

    /// Persisted label. Unknown labels read as Normal, so a state file
    /// from a newer build can never freeze the dashboard by accident.
    pub fn label(self) -> &'static str {
        match self {
            LiveUpdateSpeed::Normal => "normal",
            LiveUpdateSpeed::Low => "low",
            LiveUpdateSpeed::Paused => "paused",
        }
    }

    pub fn from_label(s: &str) -> LiveUpdateSpeed {
        match s {
            "low" => LiveUpdateSpeed::Low,
            "paused" => LiveUpdateSpeed::Paused,
            _ => LiveUpdateSpeed::Normal,
        }
    }

    /// Sample interval; None = paused, take no readings at all.
    pub fn cadence(self) -> Option<std::time::Duration> {
        match self {
            LiveUpdateSpeed::Normal => Some(std::time::Duration::from_millis(1000)),
            LiveUpdateSpeed::Low => Some(std::time::Duration::from_millis(4000)),
            LiveUpdateSpeed::Paused => None,
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            LiveUpdateSpeed::Normal => "A reading every second.",
            LiveUpdateSpeed::Low => "A reading every 4 seconds. Wakes the machine less.",
            LiveUpdateSpeed::Paused => {
                "No readings. The dashboard holds the last ones and says Paused."
            }
        }
    }

    /// How old a discharge sample may be and still count as the live
    /// series: two sample intervals, never under the old 5 seconds, so
    /// Low does not flip the graph to CPU load between its readings.
    pub fn fresh_window_secs(self) -> f64 {
        match self.cadence() {
            Some(c) => (c.as_secs_f64() * 2.0).max(5.0),
            None => f64::INFINITY,
        }
    }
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

/// Reduced motion follows the Windows Animation effects switch
/// (Settings > Accessibility > Visual effects): only an explicit
/// "animations off" answer reduces motion. An unread answer keeps
/// the normal motion Windows ships with, never a guessed one.
pub fn reduced_motion(animations_enabled: Option<bool>) -> bool {
    animations_enabled == Some(false)
}

/// Switch knob position: animated between the ends normally, snapped
/// straight to the end under reduced motion, so the state is never
/// mid-travel for someone who turned animation effects off.
pub fn switch_position(on: bool, animated: f32, reduced: bool) -> f32 {
    if reduced {
        if on {
            1.0
        } else {
            0.0
        }
    } else {
        animated.clamp(0.0, 1.0)
    }
}

/// Dashboard repaint interval: animation rate normally, but under
/// reduced motion only when the next reading is due, so the graph
/// steps once per reading instead of scrolling between them and the
/// open dashboard wakes the machine no more than the readings do.
pub fn dashboard_frame_interval(
    focused: bool,
    reduced: bool,
    cadence: std::time::Duration,
) -> std::time::Duration {
    if reduced {
        cadence
    } else if focused {
        graph_frame_interval()
    } else {
        graph_frame_interval_unfocused()
    }
}

/// egui animation time for the style: the usual twelfth of a second,
/// zero under reduced motion so egui's own animated values land on
/// their end state in the same frame.
pub fn animation_time_secs(reduced: bool) -> f32 {
    if reduced {
        0.0
    } else {
        1.0 / 12.0
    }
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
    fn smart_safe_bounds_hold() {
        let cfg = Config::default();
        for mode in [Mode::Maximum, Mode::Efficient] {
            let s = power_settings(mode, &cfg);
            let get = |n: &str| s.iter().find(|x| x.name == n).unwrap();
            // Closed lid on battery always sleeps; Energy Saver never on AC.
            assert_eq!(get("Lid action").dc, 1, "{mode:?}");
            // Opening the lid always turns the display on, portable-only.
            assert_eq!(
                (get("Lid open action").ac, get("Lid open action").dc),
                (1, 1),
                "{mode:?}"
            );
            assert!(get("Lid open action").portable_only, "{mode:?}");
            assert_eq!(get("Energy Saver threshold %").ac, 0, "{mode:?}");
            // Every setting carries its reason.
            assert!(s.iter().all(|x| x.why.starts_with("Why:")), "{mode:?}");
            // Battery guardrails hold in both modes.
            assert_eq!(get("Low battery level %").dc, 10, "{mode:?}");
            assert_eq!(get("Low battery warning").dc, 1, "{mode:?}");
            assert_eq!(get("Low battery action").dc, 0, "{mode:?}");
            assert_eq!(get("Reserve battery level %").dc, 7, "{mode:?}");
            assert!(get("Reserve battery level %").portable_only, "{mode:?}");
            // The warning ladder stays ordered: low, then reserve, then
            // critical, so no warning is skipped or stacked on another.
            assert!(
                get("Critical battery level %").dc < get("Reserve battery level %").dc
                    && get("Reserve battery level %").dc < get("Low battery level %").dc,
                "{mode:?}"
            );
            assert_eq!(get("Critical battery level %").dc, 5, "{mode:?}");
            assert_eq!(
                (
                    get("Critical battery warning").ac,
                    get("Critical battery warning").dc
                ),
                (1, 1),
                "{mode:?}"
            );
            assert!(get("Critical battery warning").portable_only, "{mode:?}");
            // Autonomous mode stays enabled so the EPP rows take
            // effect, and it applies to desktops too.
            assert_eq!(
                (get("CPU autonomous mode").ac, get("CPU autonomous mode").dc),
                (1, 1),
                "{mode:?}"
            );
            assert!(!get("CPU autonomous mode").portable_only, "{mode:?}");
            // Performance thresholds: the OS-managed ramp fallback.
            // Decrease always sits at least 20 points below increase
            // (hysteresis, no oscillation), increase never exceeds 75
            // (responsiveness kept), and the rows apply on desktops too.
            for (inc, dec) in [
                ("Perf increase E-cores %", "Perf decrease E-cores %"),
                ("Perf increase P-cores %", "Perf decrease P-cores %"),
            ] {
                assert!(!get(inc).portable_only, "{mode:?} {inc}");
                assert!(!get(dec).portable_only, "{mode:?} {dec}");
                assert!(get(inc).ac <= 75 && get(inc).dc <= 75, "{mode:?} {inc}");
                assert!(get(dec).ac + 20 <= get(inc).ac, "{mode:?} {dec}");
                assert!(get(dec).dc + 20 <= get(inc).dc, "{mode:?} {dec}");
            }
            assert_eq!(get("Critical battery action").dc, 2, "{mode:?}");
            assert!(get("Critical battery action").portable_only, "{mode:?}");
            // A wake on battery always returns to sleep quickly.
            assert_eq!(get("Unattended sleep timeout s").dc, 300, "{mode:?}");
            assert!(!get("Unattended sleep timeout s").portable_only, "{mode:?}");
            // Hybrid sleep protects the session on AC, never delays
            // lid-close sleep on battery, and applies to desktops too.
            assert_eq!(get("Hybrid sleep").ac, 1, "{mode:?}");
            assert_eq!(get("Hybrid sleep").dc, 0, "{mode:?}");
            assert!(!get("Hybrid sleep").portable_only, "{mode:?}");
            // Buttons only ever sleep, in both modes and on desktops too:
            // an accidental press never shuts the machine down.
            for name in ["Power button action", "Sleep button action"] {
                assert_eq!((get(name).ac, get(name).dc), (1, 1), "{mode:?} {name}");
                assert!(!get(name).portable_only, "{mode:?} {name}");
            }
            // Idle dim lands before screen-off on battery, stays readable,
            // and only touches portable integrated displays.
            let dim = get("Dim display after s");
            assert!(dim.portable_only, "{mode:?}");
            assert!(
                dim.dc > 0 && dim.dc < get("Monitor timeout s").dc,
                "{mode:?}"
            );
            assert!(get("Dimmed brightness %").portable_only, "{mode:?}");
            assert!(get("Dimmed brightness %").dc >= 40, "{mode:?}");
            // Adaptive brightness: never on AC, portable-only, and only
            // Efficient on battery may follow the light sensor.
            assert!(get("Adaptive brightness").portable_only, "{mode:?}");
            assert_eq!(get("Adaptive brightness").ac, 0, "{mode:?}");
            // No maximum device saving anywhere.
            assert!(get("PCIe link state").dc <= 1);
            assert!(get("Wi-Fi power saving").dc <= 2);
            // USB 3 link power never reaches maximum saving (3), and
            // applies on desktops too.
            assert!(get("USB 3 link power").ac <= 2, "{mode:?}");
            assert!(get("USB 3 link power").dc <= 2, "{mode:?}");
            assert!(!get("USB 3 link power").portable_only, "{mode:?}");
            // Video playback rows apply on desktops too, and only
            // Efficient on battery may use the power-saving levers.
            assert!(
                !get("Video playback quality bias").portable_only,
                "{mode:?}"
            );
            assert!(!get("When playing video").portable_only, "{mode:?}");
            // Media sharing never uses legacy Away Mode (2), never blocks
            // sleep on battery, and applies on desktops too.
            assert!(!get("When sharing media").portable_only, "{mode:?}");
            assert!(get("When sharing media").ac <= 1, "{mode:?}");
            assert_eq!(get("When sharing media").dc, 0, "{mode:?}");
            assert_eq!(get("Video playback quality bias").ac, 1, "{mode:?}");
            // Slideshow: available plugged in in both modes, applies
            // on desktops too, and only Efficient on battery pauses it.
            assert!(!get("Background slideshow").portable_only, "{mode:?}");
            assert_eq!(get("Background slideshow").ac, 0, "{mode:?}");
            // AHCI link power: never the deepest DEVSLP state, and
            // applies on desktops too (SATA storage is not portable-only).
            assert!(!get("AHCI link power").portable_only, "{mode:?}");
            assert!(get("AHCI link power").ac <= 2, "{mode:?}");
            assert!(get("AHCI link power").dc <= 2, "{mode:?}");
            // NVMe idle timeouts apply on desktops too, are never zero
            // (ambiguous: disable vs evaluate at once), and stay within
            // seconds so an idle drive still sleeps and heat is bounded.
            for name in ["Primary NVMe idle ms", "Secondary NVMe idle ms"] {
                assert!(!get(name).portable_only, "{mode:?} {name}");
                assert!(
                    get(name).ac >= 100 && get(name).ac <= 5000,
                    "{mode:?} {name}"
                );
                assert!(
                    get(name).dc >= 100 && get(name).dc <= 2000,
                    "{mode:?} {name}"
                );
                assert!(get(name).ac >= get(name).dc, "{mode:?} {name}");
            }
            assert!(
                get("Secondary NVMe idle ms").ac > get("Primary NVMe idle ms").ac,
                "{mode:?}"
            );
            // NVMe latency tolerance: never zero (that blocks idle
            // saving entirely), never the 200 ms Power Saver depth,
            // and the secondary budget is never tighter than primary.
            for name in ["Primary NVMe latency ms", "Secondary NVMe latency ms"] {
                assert!(!get(name).portable_only, "{mode:?} {name}");
                assert!(get(name).ac >= 15 && get(name).ac <= 100, "{mode:?} {name}");
                assert!(get(name).dc >= 15 && get(name).dc <= 100, "{mode:?} {name}");
            }
            assert!(
                get("Secondary NVMe latency ms").ac >= get("Primary NVMe latency ms").ac,
                "{mode:?}"
            );
            assert!(
                get("Secondary NVMe latency ms").dc >= get("Primary NVMe latency ms").dc,
                "{mode:?}"
            );
            // Away Mode policy off everywhere, desktops too: sleep
            // always means sleep, never a half-awake legacy state.
            assert_eq!(
                (get("Allow Away Mode").ac, get("Allow Away Mode").dc),
                (0, 0),
                "{mode:?}"
            );
            assert!(!get("Allow Away Mode").portable_only, "{mode:?}");
            // Waking always asks for sign-in, desktops too: an opened
            // lid never hands over an open session.
            assert_eq!(
                (get("Password on wake").ac, get("Password on wake").dc),
                (1, 1),
                "{mode:?}"
            );
            assert!(!get("Password on wake").portable_only, "{mode:?}");
            // Real sleep states stay available everywhere, desktops
            // too: timers decide when to sleep, this guarantees sleep
            // exists to enter instead of hibernate-only fallback.
            assert_eq!(
                (
                    get("Allow standby states").ac,
                    get("Allow standby states").dc
                ),
                (1, 1),
                "{mode:?}"
            );
            assert!(!get("Allow standby states").portable_only, "{mode:?}");
            // Adaptive display timeout applies on desktops too, and is
            // on plugged in in both modes.
            assert!(!get("Adaptive display timeout").portable_only, "{mode:?}");
            assert_eq!(get("Adaptive display timeout").ac, 1, "{mode:?}");
            // App keep-awake requests are accepted everywhere, desktops
            // too: started work and playback are never cut by a timer,
            // and the timers still govern unrequested idle time.
            for name in ["Allow display requests", "Allow system requests"] {
                assert_eq!((get(name).ac, get(name).dc), (1, 1), "{mode:?} {name}");
                assert!(!get(name).portable_only, "{mode:?} {name}");
            }
        }
        let m = power_settings(Mode::Maximum, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        assert!(
            gm("Standby timeout s").dc > 0,
            "Maximum still sleeps on battery"
        );
        assert!(gm("Monitor timeout s").dc > 0);
        assert!(gm("Plan brightness %").dc <= 80);
        assert_eq!(gm("Unattended sleep timeout s").ac, 0);
        // Maximum plugged in keeps USB 3 links fully awake.
        assert_eq!(gm("USB 3 link power").ac, 0);
        // Maximum plugged in never dims under the user.
        assert_eq!(gm("Dim display after s").ac, 0);
        assert_eq!(gm("Dim display after s").dc, 300);
        // Maximum brightness stays exact: no light sensor overrides it.
        assert_eq!(gm("Adaptive brightness").dc, 0);
        // Maximum video: performance bias everywhere, full quality
        // plugged in, balanced only on battery.
        assert_eq!(gm("Video playback quality bias").dc, 1);
        assert_eq!(
            (gm("When playing video").ac, gm("When playing video").dc),
            (0, 1)
        );
        // Maximum plugged in keeps sharing awake.
        assert_eq!(gm("When sharing media").ac, 1);
        // Maximum never freezes a chosen slideshow.
        assert_eq!(gm("Background slideshow").dc, 0);
        // Maximum lock screen: readable 5 minutes plugged in, 60 seconds
        // on battery, never lit forever.
        assert_eq!(
            (
                gm("Lock screen timeout s").ac,
                gm("Lock screen timeout s").dc
            ),
            (300, 60)
        );
        // Maximum AHCI: Active plugged in, HIPM only on battery.
        assert_eq!((gm("AHCI link power").ac, gm("AHCI link power").dc), (0, 1));
        // Maximum NVMe: waits longer before idling, bounded in seconds.
        assert_eq!(
            (gm("Primary NVMe idle ms").ac, gm("Primary NVMe idle ms").dc),
            (1000, 200)
        );
        assert_eq!(
            (
                gm("Secondary NVMe idle ms").ac,
                gm("Secondary NVMe idle ms").dc
            ),
            (5000, 2000)
        );
        // Maximum NVMe latency: shallow wake budget, never zero.
        assert_eq!(
            (
                gm("Primary NVMe latency ms").ac,
                gm("Primary NVMe latency ms").dc
            ),
            (15, 15)
        );
        assert_eq!(
            (
                gm("Secondary NVMe latency ms").ac,
                gm("Secondary NVMe latency ms").dc
            ),
            (50, 50)
        );
        assert!(!gm("Primary NVMe latency ms").portable_only);
        assert!(!gm("Secondary NVMe latency ms").portable_only);
        // Maximum lets a present user extend the display timeout.
        assert_eq!(gm("Adaptive display timeout").dc, 1);
    }

    #[test]
    fn standard_values_maximum() {
        let cfg = Config::default();
        let s = power_settings(Mode::Maximum, &cfg);
        assert_eq!(s.len(), 152);
        let get = |n: &str| s.iter().find(|x| x.name == n).unwrap().ac;
        assert_eq!(get("CPU max E-cores %"), 100);
        assert_eq!(get("CPU min E-cores %"), 5);
        assert_eq!(get("Boost mode"), 2);
        assert_eq!(get("EPP P-cores"), 0);
        assert_eq!(get("Parking min P-cores %"), 100);
        assert_eq!(get("Plan brightness %"), 100);
        assert_eq!(get("Energy Saver threshold %"), 0);
        // OS-managed ramp fallback: early up, late down, plugged in.
        assert_eq!(get("Perf increase E-cores %"), 30);
        assert_eq!(get("Perf decrease E-cores %"), 10);
    }

    #[test]
    fn standard_values_efficient() {
        let cfg = Config::default();
        let s = power_settings(Mode::Efficient, &cfg);
        assert_eq!(s.len(), 152);
        let get = |n: &str| s.iter().find(|x| x.name == n).unwrap().clone();
        // Smart Efficient: one boost lever per source, no stacked cripples.
        assert_eq!(get("CPU max P-cores %").ac, 100);
        assert_eq!((get("Boost mode").ac, get("Boost mode").dc), (1, 0));
        assert_eq!((get("EPP E-cores").ac, get("EPP E-cores").dc), (50, 75));
        assert_eq!(get("Parking min E-cores %").ac, 25);
        assert_eq!(get("Parking min P-cores %").dc, 0);
        assert_eq!(get("Standby timeout s").dc, 900);
        assert_eq!(get("Monitor timeout s").dc, 300);
        // Efficient on battery follows room light; on AC it does not.
        assert_eq!(get("Adaptive brightness").dc, 1);
        // OS-managed ramp fallback: heavier load to ramp up, sooner
        // step-down, on both sources.
        assert_eq!(
            (
                get("Perf increase E-cores %").ac,
                get("Perf increase E-cores %").dc
            ),
            (60, 75)
        );
        assert_eq!(
            (
                get("Perf decrease E-cores %").ac,
                get("Perf decrease E-cores %").dc
            ),
            (40, 50)
        );
        // Efficient video: saving levers only on battery.
        assert_eq!(get("Video playback quality bias").dc, 0);
        assert_eq!(
            (get("When playing video").ac, get("When playing video").dc),
            (1, 2)
        );
        // Efficient never lets sharing block sleep.
        assert_eq!(get("When sharing media").ac, 0);
        // Efficient pauses the slideshow on battery only.
        assert_eq!(get("Background slideshow").dc, 1);
        // Efficient lock screen: 60 seconds on both sources.
        let lock = get("Lock screen timeout s");
        assert_eq!((lock.ac, lock.dc), (60, 60));
        // Efficient AHCI: HIPM plugged in, HIPM+DIPM on battery.
        let ahci = get("AHCI link power");
        assert_eq!((ahci.ac, ahci.dc), (1, 2));
        // Efficient NVMe: Windows Balanced defaults exactly.
        let nvme = get("Primary NVMe idle ms");
        assert_eq!((nvme.ac, nvme.dc), (200, 100));
        let nvme2 = get("Secondary NVMe idle ms");
        assert_eq!((nvme2.ac, nvme2.dc), (2000, 1000));
        // Efficient NVMe latency: Windows Balanced defaults exactly.
        let lat = get("Primary NVMe latency ms");
        assert_eq!((lat.ac, lat.dc), (15, 50));
        let lat2 = get("Secondary NVMe latency ms");
        assert_eq!((lat2.ac, lat2.dc), (100, 100));
        // Efficient on battery keeps the display timeout exact.
        assert_eq!(get("Adaptive display timeout").dc, 0);
        let es = get("Energy Saver threshold %");
        assert_eq!((es.ac, es.dc), (0, 50));
        // AC and DC genuinely differ where the reason differs.
        assert!(s.iter().filter(|x| x.ac != x.dc).count() >= 10);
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
    fn maximum_timers_are_opt_in_and_ac_only() {
        // Default: never plugged in, exactly the old Maximum table,
        // battery guardrails fixed.
        let cfg = Config::default();
        assert_eq!(cfg.maximum_standby_minutes, 0);
        assert_eq!(cfg.maximum_monitor_minutes, 0);
        let m = power_settings(Mode::Maximum, &cfg);
        let get = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (get("Standby timeout s").ac, get("Standby timeout s").dc),
            (0, 1800)
        );
        assert_eq!(
            (get("Monitor timeout s").ac, get("Monitor timeout s").dc),
            (0, 600)
        );
        assert_eq!(get("Hibernate timeout s").ac, 0);
        assert_eq!(get("Dim display after s").ac, 0);

        // Chosen timers apply plugged in only; screen and sleep stay
        // independent, hibernate follows sleep, dim precedes blank,
        // and the battery guardrails never move.
        let (cfg, notes) =
            Config::from_toml("maximum_standby_minutes = 60\nmaximum_monitor_minutes = 20\n")
                .unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let m = power_settings(Mode::Maximum, &cfg);
        let get = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (get("Standby timeout s").ac, get("Standby timeout s").dc),
            (3600, 1800)
        );
        assert_eq!(
            (get("Monitor timeout s").ac, get("Monitor timeout s").dc),
            (1200, 600)
        );
        assert_eq!(get("Hibernate timeout s").ac, 5400);
        assert_eq!(get("Dim display after s").ac, 600);
        // Efficient is untouched by the Maximum timers.
        let e = power_settings(Mode::Efficient, &cfg);
        let standby = e.iter().find(|x| x.name == "Standby timeout s").unwrap();
        assert_eq!((standby.ac, standby.dc), (1800, 900));

        // Out-of-range values clamp to the caps, never apply raw.
        let (cfg, fixed) =
            Config::from_toml("maximum_standby_minutes = 9999\nmaximum_monitor_minutes = 9999\n")
                .unwrap();
        assert_eq!(cfg.maximum_standby_minutes, 240);
        assert_eq!(cfg.maximum_monitor_minutes, 120);
        assert_eq!(fixed.len(), 2);

        // Screen longer than sleep is named as a likely mistake.
        let cfg = Config {
            maximum_standby_minutes: 30,
            maximum_monitor_minutes: 60,
            ..Default::default()
        };
        assert!(cfg
            .warnings()
            .iter()
            .any(|w| w.contains("Maximum screen-off timer")));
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
        assert_eq!(choose_refresh(Mode::Efficient, &cfg, &rates), Some(120));
        assert_eq!(choose_refresh(Mode::Efficient, &cfg, &[48, 90]), Some(90));
        assert_eq!(choose_refresh(Mode::Maximum, &cfg, &[]), None);
        // Explicit 60 is the user's word, not the smart sentinel.
        let explicit = Config {
            efficient_refresh_hz: 60,
            ..Default::default()
        };
        assert_eq!(
            choose_refresh(Mode::Efficient, &explicit, &[60, 120, 165]),
            Some(60)
        );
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
    fn log_sections_collapse_verify_and_why_with_honest_summaries() {
        let mut log = vec![
            LogLine::grouped("Laptop: X".into(), LogLevel::Info, LogGroup::Scan),
            LogLine::grouped("Maximum applied".into(), LogLevel::Ok, LogGroup::Apply),
        ];
        for i in 1..=152 {
            log.push(LogLine::grouped(
                format!("Setting {i}: AC=1 DC=2 OK"),
                LogLevel::Info,
                LogGroup::Verify,
            ));
        }
        for i in 1..=152 {
            log.push(LogLine::grouped(
                format!("Setting {i}: Why: reason"),
                LogLevel::Info,
                LogGroup::Why,
            ));
        }
        log.push(LogLine::grouped(
            "Restart once".into(),
            LogLevel::Warn,
            LogGroup::Manual,
        ));
        let sections = log_sections(&log);
        assert_eq!(sections.len(), 5);
        assert_eq!(sections[2].summary, "152/152 read back correct");
        assert_eq!(sections[3].summary, "152 settings explained");
        assert!(sections[2].group.starts_collapsed());
        assert!(sections[3].group.starts_collapsed());
        assert!(!sections[1].group.starts_collapsed());
        assert_eq!(sections[4].warnings, 1);
        // A differing readback is named, never hidden in the count.
        log[3].text = "Setting 2: intended AC=1 DC=2, actual AC=9 DC=2".into();
        let sections = log_sections(&log);
        assert_eq!(sections[2].summary, "151/152 read back correct, 1 differ");
    }

    #[test]
    fn split_manual_keeps_actions_and_counts_why() {
        let manual = vec![
            "Vendor profile is a manual step.".to_string(),
            "CPU min %: Why: idle floor stays low".to_string(),
            "Restart Windows once.".to_string(),
            "EPP %: Why: performance bias".to_string(),
        ];
        let (actions, why) = split_manual(&manual);
        assert_eq!(actions.len(), 2);
        assert_eq!(why, 2);
        assert!(actions.iter().all(|a| !a.contains("Why:")));
    }

    #[test]
    fn progress_counter_is_not_a_new_log_step() {
        assert_eq!(
            progress_log_key("Writing power values (57/152)"),
            "Writing power values"
        );
        assert_eq!(progress_log_key("Plan created"), "Plan created");
        assert_eq!(progress_log_key("Step (beta)"), "Step (beta)");
        assert_eq!(elapsed_label(7), "0:07");
        assert_eq!(elapsed_label(754), "12:34");
        assert_eq!(elapsed_label(3723), "1:02:03");
    }

    #[test]
    fn diagnostic_export_groups_and_collapses_reference_bulk() {
        let hw = Hardware {
            manufacturer: "Micro-Star".into(),
            model: "Notebook 14".into(),
            secure_boot: Some(true),
            firewall_off_profiles: Some(Vec::new()),
            ..Default::default()
        };
        let mut log = vec![LogLine::grouped(
            "Maximum applied".into(),
            LogLevel::Ok,
            LogGroup::Apply,
        )];
        for i in 1..=152 {
            log.push(LogLine::grouped(
                format!("Setting {i}: AC=1 DC=2 OK"),
                LogLevel::Info,
                LogGroup::Verify,
            ));
        }
        let d = diagnostic(
            &hw,
            &Config::default(),
            None,
            None,
            &log,
            "2026-01-01 12:00",
        );
        assert!(d.contains("## Session log (grouped)"), "{d}");
        assert!(d.contains("### Verify readback - 152/152 read back correct"));
        assert!(!d.contains("Setting 57: AC=1"), "bulk must collapse: {d}");
        assert!(d.contains("errors,"));
        let healthy = healthy_checks(&hw);
        assert!(healthy.iter().any(|h| h.contains("Secure Boot")));
        assert!(healthy.iter().any(|h| h.contains("firewall")));
        // Unknown is never a pass.
        let unknown = healthy_checks(&Hardware::default());
        assert!(!unknown.iter().any(|h| h.contains("Secure Boot")));
    }

    #[test]
    fn diagnose_sorts_errors_before_warnings_before_info() {
        let hw = Hardware::default();
        let log = vec![LogLine::new("boom".into(), LogLevel::Error)];
        let problems = diagnose(&hw, &Config::default(), None, None, &log);
        let ranks: Vec<u8> = problems
            .iter()
            .map(|p| match p.severity {
                Severity::Error => 0,
                Severity::Warn => 1,
                Severity::Info => 2,
            })
            .collect();
        let mut sorted = ranks.clone();
        sorted.sort_unstable();
        assert_eq!(ranks, sorted);
        assert_eq!(problems[0].severity, Severity::Error);
        let (e, w, i) = problem_counts(&problems);
        assert_eq!(e + w + i, problems.len());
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
        assert_eq!(choose_refresh(Mode::Efficient, &cfg, &[30, 48]), Some(48));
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
        assert!(hybrid_cpu_hint("13th Gen Intel(R) Core(TM) i7-13700H"));
        assert!(hybrid_cpu_hint("13th Gen Intel(R) Core(TM) i9-13980HX"));
        assert!(hybrid_cpu_hint("Intel(R) Core(TM) i7-13700H"));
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
                // Legacy efficiency values are set only in Efficient
                // (Maximum removes them); the modern battery-saver
                // value is explicit in both modes (0 Maximum, 1
                // Efficient) so a user's own saver choice cannot
                // throttle frame rate in Maximum.
                assert_eq!(
                    has_legacy,
                    legacy && mode == Mode::Efficient,
                    "major {major:?} legacy"
                );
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
            assert!(
                !w.iter().any(|x| x.value == "HwSchMode"),
                "HAGS is the user/driver choice, never forced"
            );
            assert_eq!(find(w, "GameDVR_Enabled").val, Some(RegVal::Dword(0)));
            assert_eq!(find(w, "AppCaptureEnabled").val, Some(RegVal::Dword(0)));
            assert!(
                !w.iter().any(|x| x.value == "AllowGameDVR"),
                "no policy overreach"
            );
        }
        assert!(!max.iter().any(|x| x.value == "GlobalUserDisabled"));
        assert!(
            !eff.iter().any(|x| x.value == "GlobalUserDisabled"),
            "background apps never globally disabled"
        );
        assert!(
            !max.iter().any(|x| x.value == "PowerThrottlingOff"),
            "no proven foreground gain, never forced"
        );
        assert!(!eff.iter().any(|x| x.value == "PowerThrottlingOff"));
        // MMCSS: Maximum reserves the documented minimum 10% for
        // low-priority work and raises the network throttle cap to the
        // documented maximum 70; Efficient restores the Windows 20 and
        // 10. The tweak values 0 (clamped to 20), 100 (disables MMCSS)
        // and FFFFFFFF (disables network protection) are never written.
        assert_eq!(
            find(&max, "SystemResponsiveness").val,
            Some(RegVal::Dword(10))
        );
        assert_eq!(
            find(&eff, "SystemResponsiveness").val,
            Some(RegVal::Dword(20))
        );
        assert_eq!(
            find(&max, "NetworkThrottlingIndex").val,
            Some(RegVal::Dword(70))
        );
        assert_eq!(
            find(&eff, "NetworkThrottlingIndex").val,
            Some(RegVal::Dword(10))
        );
        for w in [&max, &eff] {
            for value in ["SystemResponsiveness", "NetworkThrottlingIndex"] {
                let write = find(w, value);
                assert_eq!(&*write.hive, "HKLM");
                assert!(write.key.ends_with(r"Multimedia\SystemProfile"), "{value}");
                assert!(
                    !matches!(
                        write.val,
                        Some(RegVal::Dword(0))
                            | Some(RegVal::Dword(100))
                            | Some(RegVal::Dword(u32::MAX))
                    ),
                    "{value} never writes a tweak value"
                );
            }
        }
        // Foreground scheduling: both modes restore the documented
        // default 2 (short, variable, foreground 3:1 on a
        // workstation). The Background services value 0x18, the
        // decimal-26 mistake 0x1A and every other tweak value are
        // never written.
        for w in [&max, &eff] {
            let write = find(w, "Win32PrioritySeparation");
            assert_eq!(write.val, Some(RegVal::Dword(2)));
            assert_eq!(&*write.hive, "HKLM");
            assert_eq!(write.key, PRIORITY_CONTROL_KEY);
            assert!(
                !matches!(
                    write.val,
                    Some(RegVal::Dword(0x18)) | Some(RegVal::Dword(0x1A))
                ),
                "long fixed equal scheduling is never written"
            );
        }
        assert_eq!(
            find(&eff, "HighEfficiencyModeEnabled").val,
            Some(RegVal::Dword(1))
        );
        assert_eq!(
            find(&max, "HighEfficiencyModeEnabled").val,
            Some(RegVal::Dword(0)),
            "Maximum turns Memory Saver off explicitly, so a user's own saver choice cannot discard tabs in Maximum"
        );
        // Browser speed policies: Maximum stops intensive background
        // timer throttling and battery-saver frame throttling,
        // Efficient enables both savers at the balanced level, and
        // hardware acceleration is on in both modes by default.
        assert_eq!(
            find(&max, "IntensiveWakeUpThrottlingEnabled").val,
            Some(RegVal::Dword(0))
        );
        assert_eq!(
            find(&eff, "IntensiveWakeUpThrottlingEnabled").val,
            Some(RegVal::Dword(1))
        );
        assert_eq!(
            find(&max, "BatterySaverModeAvailability").val,
            Some(RegVal::Dword(0))
        );
        assert_eq!(
            find(&eff, "BatterySaverModeAvailability").val,
            Some(RegVal::Dword(1)),
            "below-threshold value, never the deprecated 2"
        );
        assert_eq!(
            find(&eff, "MemorySaverModeSavings").val,
            Some(RegVal::Dword(1)),
            "balanced by default, not maximum savings"
        );
        for w in [&max, &eff] {
            assert_eq!(
                find(w, "HardwareAccelerationModeEnabled").val,
                Some(RegVal::Dword(1))
            );
        }
        // Hardware acceleration off removes the policy instead of
        // forcing software rendering.
        let no_accel = Config {
            browser_hardware_acceleration: false,
            ..Config::default()
        };
        let w = registry_plan(
            Mode::Maximum,
            &no_accel,
            Some(200),
            BrowserPresence {
                chrome: true,
                brave: true,
            },
        );
        assert_eq!(find(&w, "HardwareAccelerationModeEnabled").val, None);
        assert_eq!(
            find(&eff, "BackgroundModeEnabled").val,
            Some(RegVal::Dword(0))
        );
        assert_eq!(find(&eff, "EfficiencyMode").val, Some(RegVal::Dword(5)));
        assert_eq!(find(&max, "EfficiencyMode").val, None);
        // Windowed-games flip model: both modes plan the one flag
        // in the global DirectX string; the platform merges it, so
        // the plan itself must never carry a whole-string value
        // that could clobber Auto HDR or variable refresh rate.
        for w in [&max, &eff] {
            let write = find(w, DIRECTX_GLOBAL_VALUE);
            assert_eq!(&*write.hive, "HKCU");
            assert_eq!(write.key, GPU_PREF_KEY);
            assert_eq!(
                write.val,
                Some(RegVal::Str("SwapEffectUpgradeEnable=1;".into()))
            );
        }
    }

    #[test]
    fn directx_global_merge_keeps_other_flags() {
        assert_eq!(
            merge_directx_global_settings(None),
            "SwapEffectUpgradeEnable=1;"
        );
        assert_eq!(
            merge_directx_global_settings(Some("")),
            "SwapEffectUpgradeEnable=1;"
        );
        // Existing flags keep their values and order; only the
        // flip-model flag flips, wherever it sits.
        assert_eq!(
            merge_directx_global_settings(Some(
                "AutoHDREnable=0;SwapEffectUpgradeEnable=0;VRROptimizeEnable=1;"
            )),
            "AutoHDREnable=0;SwapEffectUpgradeEnable=1;VRROptimizeEnable=1;"
        );
        assert_eq!(
            merge_directx_global_settings(Some("AutoHDREnable=1;")),
            "AutoHDREnable=1;SwapEffectUpgradeEnable=1;"
        );
        // A duplicated flag collapses to the single set value, and
        // merging an already-merged string changes nothing, so
        // drift checks stay quiet after apply.
        let once = merge_directx_global_settings(Some(
            "SwapEffectUpgradeEnable=0;AutoHDREnable=1;SwapEffectUpgradeEnable=0;",
        ));
        assert_eq!(once, "SwapEffectUpgradeEnable=1;AutoHDREnable=1;");
        assert_eq!(merge_directx_global_settings(Some(&once)), once);
        // The rollback snapshot validator accepts this value in
        // the GPU-preference key, so the previous string restores.
        let entry = (
            "HKCU".to_string(),
            GPU_PREF_KEY.to_string(),
            DIRECTX_GLOBAL_VALUE.to_string(),
            Some(RegVal::Str("AutoHDREnable=0;".into())),
        );
        assert!(validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "",
            &[],
            std::slice::from_ref(&entry),
            0
        )
        .is_ok());
    }

    #[test]
    fn browser_gpu_pref_is_smart_per_source() {
        let smart = Config::default();
        // Smart: discrete only in Maximum plugged in; integrated on
        // battery in both modes so the discrete GPU can sleep;
        // system default in Efficient plugged in.
        assert_eq!(browser_gpu_pref(Mode::Maximum, &smart, Some(true), true), 2);
        assert_eq!(browser_gpu_pref(Mode::Maximum, &smart, None, true), 2);
        assert_eq!(
            browser_gpu_pref(Mode::Maximum, &smart, Some(false), true),
            1
        );
        assert_eq!(
            browser_gpu_pref(Mode::Efficient, &smart, Some(true), true),
            0
        );
        assert_eq!(
            browser_gpu_pref(Mode::Efficient, &smart, Some(false), true),
            1
        );
        // Discrete in Maximum: battery too, by explicit choice.
        let discrete = Config {
            browser_gpu_preference: 1,
            ..Config::default()
        };
        assert_eq!(
            browser_gpu_pref(Mode::Maximum, &discrete, Some(false), true),
            2
        );
        assert_eq!(
            browser_gpu_pref(Mode::Efficient, &discrete, Some(true), true),
            1
        );
        // Integrated always: never wakes the discrete GPU.
        let integrated = Config {
            browser_gpu_preference: 2,
            ..Config::default()
        };
        assert_eq!(
            browser_gpu_pref(Mode::Maximum, &integrated, Some(true), true),
            1
        );
        // No hybrid pair: never a fake integrated pin.
        assert_eq!(
            browser_gpu_pref(Mode::Efficient, &smart, Some(false), false),
            0
        );
        assert_eq!(
            browser_gpu_pref(Mode::Maximum, &integrated, Some(true), false),
            0
        );
        // Config bounds: out-of-range choices clamp, never apply raw.
        let (cfg, _) =
            Config::from_toml("browser_gpu_preference = 9\nefficient_memory_saver_level = 7\n")
                .unwrap();
        assert_eq!(cfg.browser_gpu_preference, 2);
        assert_eq!(cfg.efficient_memory_saver_level, 2);
        assert!(Config::default().browser_hardware_acceleration);
    }

    #[test]
    fn app_gpu_pref_matrix_and_persistence() {
        // Smart mirrors the browser rule.
        assert_eq!(
            app_gpu_pref(0, Mode::Maximum, Some(true), true, true),
            Some(2)
        );
        assert_eq!(app_gpu_pref(0, Mode::Maximum, None, true, true), Some(2));
        assert_eq!(
            app_gpu_pref(0, Mode::Maximum, Some(false), true, true),
            Some(1)
        );
        assert_eq!(
            app_gpu_pref(0, Mode::Efficient, Some(true), true, true),
            Some(0)
        );
        assert_eq!(
            app_gpu_pref(0, Mode::Efficient, Some(false), true, true),
            Some(1)
        );
        // Explicit choices hold in both modes and sources.
        assert_eq!(
            app_gpu_pref(1, Mode::Efficient, Some(false), true, true),
            Some(2)
        );
        assert_eq!(
            app_gpu_pref(2, Mode::Maximum, Some(true), true, true),
            Some(1)
        );
        assert_eq!(
            app_gpu_pref(3, Mode::Maximum, Some(true), true, true),
            Some(0)
        );
        // No discrete GPU: nothing written, ever.
        assert_eq!(
            app_gpu_pref(1, Mode::Maximum, Some(true), false, false),
            None
        );
        assert_eq!(
            app_gpu_pref(0, Mode::Maximum, Some(true), false, false),
            None
        );
        // Two discrete cards: no fake integrated pin.
        assert_eq!(
            app_gpu_pref(2, Mode::Maximum, Some(true), false, true),
            Some(0)
        );
        assert_eq!(
            app_gpu_pref(0, Mode::Efficient, Some(false), false, true),
            Some(0)
        );
        // Persistence round-trip + salvage + dedup.
        let text = "[[gpu_apps]]\npath = 'C:\\\\Apps\\\\Editor.exe'\npreference = 1\n\n[[gpu_apps]]\npath = 'c:\\\\apps\\\\editor.exe'\npreference = 9\n\n[[gpu_apps]]\npath = ''\npreference = 0\n";
        let (cfg, _) = Config::from_toml(text).unwrap();
        assert_eq!(cfg.gpu_apps.len(), 1);
        assert_eq!(cfg.gpu_apps[0].preference, 1);
        assert_eq!(cfg.gpu_apps[0].display_name(), "Editor");
        let saved = cfg.to_toml();
        let (again, _) = Config::from_toml(&saved).unwrap();
        assert_eq!(again.gpu_apps, cfg.gpu_apps);
        // Rollback snapshot accepts the exact-path GPU value, so the
        // previous preference restores exactly.
        let entry = (
            "HKCU".to_string(),
            GPU_PREF_KEY.to_string(),
            r"C:\Apps\Editor.exe".to_string(),
            Some(RegVal::Str("GpuPreference=1;".into())),
        );
        assert!(validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "",
            &[],
            std::slice::from_ref(&entry),
            0
        )
        .is_ok());
    }

    #[test]
    fn squirrel_paths_resolve_to_newest_real_exe() {
        let dirs = |dir: &str| -> Vec<String> {
            match dir {
                r"C:\Users\x\AppData\Local\Discord" => {
                    vec!["app-1.0.9".into(), "app-1.0.10".into(), "packages".into()]
                }
                r"C:\Users\x\AppData\Local\Discord\app-1.0.10" => {
                    vec!["Discord.exe".into(), "Squirrel.exe".into()]
                }
                _ => Vec::new(),
            }
        };
        let exists = |p: &str| p.ends_with("Discord.exe");
        // Picked the launcher: resolves to newest real exe.
        assert_eq!(
            squirrel_resolve(
                r"C:\Users\x\AppData\Local\Discord\Update.exe",
                &exists,
                &dirs
            )
            .as_deref(),
            Some(r"C:\Users\x\AppData\Local\Discord\app-1.0.10\Discord.exe")
        );
        // Picked an old version: follows the update.
        assert_eq!(
            squirrel_resolve(
                r"C:\Users\x\AppData\Local\Discord\app-1.0.9\Discord.exe",
                &exists,
                &dirs
            )
            .as_deref(),
            Some(r"C:\Users\x\AppData\Local\Discord\app-1.0.10\Discord.exe")
        );
        // Plain app: untouched.
        assert_eq!(
            squirrel_resolve(r"C:\Apps\Editor.exe", &exists, &dirs),
            None
        );
        // Identity claims collide across spellings, so a category
        // default can never overwrite the user's choice.
        let user = gpu_app_claim_keys(r"C:\Users\x\AppData\Local\Discord\Update.exe");
        let found = gpu_app_claim_keys(r"c:\users\x\appdata\local\discord\app-1.0.10\Discord.exe");
        assert!(found.iter().any(|k| user.contains(k)));
        assert_eq!(
            normalize_windows_path(r#""C:/Apps//Editor.exe\""#),
            r"C:\Apps\Editor.exe"
        );
        assert_eq!(parse_gpu_pref_value("GpuPreference=2;"), Some(2));
        assert_eq!(
            parse_gpu_pref_value("SwapEffectUpgradeEnable=1;GpuPreference=1;"),
            Some(1)
        );
        assert_eq!(parse_gpu_pref_value("AppStatus=4096;"), None);
    }

    #[test]
    fn gpu_pref_merge_hives_verdict_and_switch() {
        // Sibling tokens survive a preference write, in order.
        assert_eq!(
            merge_gpu_pref_value(Some("AutoHDREnable=0;GpuPreference=1;"), 2),
            "AutoHDREnable=0;GpuPreference=2;"
        );
        assert_eq!(
            merge_gpu_pref_value(Some("SwapEffectUpgradeEnable=0;"), 2),
            "SwapEffectUpgradeEnable=0;GpuPreference=2;"
        );
        assert_eq!(merge_gpu_pref_value(None, 2), "GpuPreference=2;");
        assert_eq!(
            merge_gpu_pref_value(Some("GpuPreference=1;GpuPreference=0;"), 2),
            "GpuPreference=2;"
        );
        // Hive choice: same user HKCU only; different admin also
        // writes the signed-in user's hive; junk SID never spliced.
        assert_eq!(
            gpu_pref_hives(Some("S-1-5-21-1-2-3-1001"), Some("S-1-5-21-1-2-3-1001")),
            vec!["HKCU".to_string()]
        );
        assert_eq!(
            gpu_pref_hives(Some("S-1-5-21-1-2-3-500"), Some("S-1-5-21-1-2-3-1001")),
            vec!["HKCU".to_string(), "HKU\\S-1-5-21-1-2-3-1001".to_string()]
        );
        assert_eq!(
            gpu_pref_hives(Some("S-1-5-21-1-2-3-500"), Some("evil\\..\\SAM")),
            vec!["HKCU".to_string()]
        );
        assert_eq!(gpu_pref_hives(None, None), vec!["HKCU".to_string()]);
        // Per-process verdict from PDH instance names.
        let inst = |pid: u32, lo: u32, v: f64| {
            (
                format!("pid_{pid}_luid_0x00000000_0x{lo:08X}_phys_0_eng_0_engtype_3D"),
                v,
            )
        };
        let display = [(0, 0x1111)];
        // Classic hybrid: display LUID is integrated.
        assert_eq!(
            app_gpu_verdict(
                &[42],
                &[inst(42, 0x2222, 30.0)],
                Some(&display),
                Some(false)
            ),
            AppGpuVerdict::Discrete
        );
        assert_eq!(
            app_gpu_verdict(
                &[42],
                &[inst(42, 0x1111, 30.0)],
                Some(&display),
                Some(false)
            ),
            AppGpuVerdict::Integrated
        );
        assert_eq!(
            app_gpu_verdict(
                &[42],
                &[inst(42, 0x1111, 5.0), inst(42, 0x2222, 30.0)],
                Some(&display),
                Some(false)
            ),
            AppGpuVerdict::Both
        );
        // Zero utilisation is an existing engine, not work.
        assert_eq!(
            app_gpu_verdict(&[42], &[inst(42, 0x2222, 0.0)], Some(&display), Some(false)),
            AppGpuVerdict::NoGpuWork
        );
        // Another process's work never counts; mux swaps roles.
        assert_eq!(
            app_gpu_verdict(&[42], &[inst(7, 0x2222, 30.0)], Some(&display), Some(false)),
            AppGpuVerdict::NoGpuWork
        );
        assert_eq!(
            app_gpu_verdict(&[42], &[inst(42, 0x1111, 30.0)], Some(&display), Some(true)),
            AppGpuVerdict::Discrete
        );
        assert_eq!(
            app_gpu_verdict(&[], &[inst(42, 0x2222, 30.0)], Some(&display), Some(false)),
            AppGpuVerdict::NotRunning
        );
        assert_eq!(
            app_gpu_verdict(&[42], &[inst(42, 0x2222, 30.0)], None, None),
            AppGpuVerdict::Unknown
        );
        assert_eq!(
            parse_gpu_engine_instance("pid_42_luid_0x00000000_0x00002222_phys_0_eng_0_engtype_3D"),
            Some((42, (0, 0x2222)))
        );
        // Chromium switch only for proven Chromium/Electron.
        assert_eq!(
            chromium_gpu_switch("Discord.exe", true, 2),
            Some("--force-high-performance-gpu")
        );
        assert_eq!(
            chromium_gpu_switch("chrome.exe", false, 1),
            Some("--force-low-power-gpu")
        );
        assert_eq!(chromium_gpu_switch("Editor.exe", false, 2), None);
        assert_eq!(chromium_gpu_switch("Discord.exe", true, 0), None);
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
        assert!(!w.iter().any(|x| x.value == "HwSchMode"));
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
        assert_eq!(eff[0].val, None, "useful apps stay on in Efficient too");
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
            Ok(match target {
                Some(x) if x.value == "AutoGameModeEnabled" => Some(RegVal::Dword(0)),
                Some(x) => x.val.clone(),
                None => None,
            })
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("Game Mode"));
    }

    #[test]
    fn gpu_pref_sibling_tokens_expand_strip_and_stale_original() {
        let write = RegWrite {
            hive: "HKCU".into(),
            key: GPU_PREF_KEY.into(),
            value: r"C:\Apps\Discord.exe".into(),
            val: Some(RegVal::Str("GpuPreference=2;".into())),
            label: "GPU preference 2".into(),
        };
        // Sibling tokens beside the written preference are not drift.
        let drift = registry_drift(std::slice::from_ref(&write), &|_h, _k, _v| {
            Ok(Some(RegVal::Str(
                "AutoHDREnable=1;GpuPreference=2;SwapEffectUpgradeEnable=0;".into(),
            )))
        });
        assert!(drift.is_empty(), "{drift:?}");
        // A different preference beside siblings still is.
        let drift = registry_drift(std::slice::from_ref(&write), &|_h, _k, _v| {
            Ok(Some(RegVal::Str("AutoHDREnable=1;GpuPreference=1;".into())))
        });
        assert_eq!(drift.len(), 1);
        // Expansion covers HKCU + signed-in HKU, global string stays.
        let global = RegWrite {
            value: DIRECTX_GLOBAL_VALUE.into(),
            val: Some(RegVal::Str("SwapEffectUpgradeEnable=1;".into())),
            ..write.clone()
        };
        let expanded = expand_gpu_pref_writes(
            vec![write.clone(), global],
            &["HKCU".to_string(), r"HKU\S-1-5-21-1-2-3-1001".to_string()],
        );
        assert_eq!(expanded.len(), 3);
        assert_eq!(&*expanded[1].hive, r"HKU\S-1-5-21-1-2-3-1001");
        assert_eq!(&*expanded[2].hive, "HKCU");
        // Snapshot validator accepts the HKU GPU pin, rejects junk SID.
        let entry = |hive: &str| {
            (
                hive.to_string(),
                GPU_PREF_KEY.to_string(),
                r"C:\Apps\Discord.exe".to_string(),
                Some(RegVal::Str("AutoHDREnable=1;".into())),
            )
        };
        assert!(validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "",
            &[],
            std::slice::from_ref(&entry(r"HKU\S-1-5-21-1-2-3-1001")),
            60
        )
        .is_ok());
        assert!(validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "",
            &[],
            std::slice::from_ref(&entry(r"HKU\evil")),
            60
        )
        .is_err());
        // Clearing strips only our token.
        assert_eq!(
            strip_gpu_pref_value(Some("AutoHDREnable=1;GpuPreference=2;")),
            Some("AutoHDREnable=1;".to_string())
        );
        assert_eq!(strip_gpu_pref_value(Some("GpuPreference=2;")), None);
        // Stale original: user changed it since our write.
        assert_eq!(
            gpu_original_to_snapshot(
                Some("GpuPreference=1;"),
                Some("GpuPreference=2;"),
                Some("AutoHDREnable=1;GpuPreference=0;")
            ),
            Some("AutoHDREnable=1;GpuPreference=0;".to_string())
        );
        assert_eq!(
            gpu_original_to_snapshot(
                Some("GpuPreference=1;"),
                Some("GpuPreference=2;"),
                Some("GpuPreference=2;")
            ),
            Some("GpuPreference=1;".to_string())
        );
    }

    #[test]
    fn registry_drift_checks_gpu_pref_zero_startup_and_read_errors() {
        let writes = vec![
            RegWrite {
                hive: "HKCU".into(),
                key: r"Software\Microsoft\DirectX\UserGpuPreferences".into(),
                value: "C:\\x.exe".into(),
                val: Some(RegVal::Str("GpuPreference=0;".into())),
                label: "GPU preference 0".into(),
            },
            RegWrite {
                hive: "HKCU".into(),
                key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
                    .into(),
                value: "ExampleApp".into(),
                val: Some(RegVal::Binary(vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
                label: "Startup OFF: ExampleApp".into(),
            },
            RegWrite {
                hive: "HKCU".into(),
                key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
                    .into(),
                value: "UsefulApp".into(),
                val: None,
                label: "Startup ON: UsefulApp".into(),
            },
        ];
        // GpuPreference=0 absent is a match; a missing StartupApproved
        // blob under a disabled app is drift (Windows defaults it on).
        let drift = registry_drift(&writes, &|_h, _k, _v| Ok(None));
        assert_eq!(drift.len(), 1, "{drift:?}");
        assert!(drift[0].contains("Startup OFF"), "{drift:?}");
        // Stored GpuPreference=2 against intended 0 is drift; disabled
        // blob with a rewritten timestamp still matches; enabled blob
        // kept by Windows matches intended-on.
        let drift = registry_drift(&writes, &|_h, k, v| {
            Ok(if k.contains("UserGpuPreferences") {
                Some(RegVal::Str("GpuPreference=2;".into()))
            } else if v == "ExampleApp" {
                Some(RegVal::Binary(vec![3, 0, 0, 0, 9, 9, 9, 9, 9, 9, 9, 9]))
            } else {
                Some(RegVal::Binary(vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]))
            })
        });
        assert_eq!(drift.len(), 1, "{drift:?}");
        assert!(drift[0].contains("GPU preference"), "{drift:?}");
        // A read error is reported, never a match for delete-intended.
        let drift = registry_drift(&writes[2..], &|_h, _k, _v| Err(5));
        assert_eq!(drift.len(), 1, "{drift:?}");
        assert!(drift[0].contains("could not be read"), "{drift:?}");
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
        // Hybrid sleep may be absent on Modern Standby machines: skipped
        // with a reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Hybrid sleep" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No sleep button on this keyboard: same skipped-with-reason rule.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Sleep button action" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No multimedia subgroup on this system: all three multimedia rows are
        // skipped with a reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.subgroup == SUB_MULTIMEDIA {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 3);
        assert!(drift.iter().all(|d| d.contains("not present")), "{drift:?}");
        // No console-lock timeout row on this system: skipped with a
        // reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Lock screen timeout s" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No AHCI row on this system (NVMe-only storage): skipped with
        // a reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "AHCI link power" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No Away Mode policy row on this system: skipped with a
        // reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Allow Away Mode" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No password-on-wake row on this system: skipped with a
        // reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Password on wake" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No allow-standby row on this system (Modern Standby):
        // skipped with a reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Allow standby states" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No adaptive display timeout row on this system: skipped
        // with a reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Adaptive display timeout" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No app keep-awake request rows on this system: skipped
        // with a reason, never permanent drift.
        for name in ["Allow display requests", "Allow system requests"] {
            let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
                if s.name == name {
                    None
                } else {
                    Some((s.ac, s.dc))
                }
            });
            assert_eq!(drift.len(), 1, "{name}");
            assert!(drift[0].contains("not present"), "{name} {drift:?}");
        }
        // No autonomous mode row on this system (no hardware
        // P-states): skipped with a reason, never permanent drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "CPU autonomous mode" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 1);
        assert!(drift[0].contains("not present"), "{drift:?}");
        // No performance threshold rows on this system: skipped with
        // a reason, never permanent drift.
        for name in ["Perf increase E-cores %", "Perf decrease E-cores %"] {
            let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
                if s.name == name {
                    None
                } else {
                    Some((s.ac, s.dc))
                }
            });
            assert_eq!(drift.len(), 1, "{name}");
            assert!(drift[0].contains("not present"), "{name} {drift:?}");
        }
        // No NVMe idle timeout rows on this system (SATA-only storage
        // or a vendor NVMe driver): skipped with a reason, never
        // permanent drift.
        for name in [
            "Primary NVMe idle ms",
            "Secondary NVMe idle ms",
            "Primary NVMe latency ms",
            "Secondary NVMe latency ms",
        ] {
            let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
                if s.name == name {
                    None
                } else {
                    Some((s.ac, s.dc))
                }
            });
            assert_eq!(drift.len(), 1, "{name}");
            assert!(drift[0].contains("not present"), "{name} {drift:?}");
        }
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
        let d = diagnostic(
            &Hardware::default(),
            &Config::default(),
            Some(&r),
            None,
            &[],
            "",
        );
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
        let d = diagnostic(
            &hw,
            &Config::default(),
            Some(&r),
            None,
            &[],
            "2026-01-01 12:00",
        );
        assert!(d.contains("25/25 power values matched on readback"));
        assert!(d.contains("discharging about 12.4 W"));
        assert!(d.contains("single-stick"));
        assert!(!d.contains("Machine class: desktop"));
        let desktop = Hardware {
            chassis: Some(3),
            ..Default::default()
        };
        let d = diagnostic(&desktop, &Config::default(), None, None, &[], "");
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
        // Update relaunch waits for the old copy; plain launch does not.
        assert!(launch_waits_for_previous(&["--updated".to_string()], false));
        assert!(launch_waits_for_previous(&["--elevated".to_string()], true));
        assert!(!launch_waits_for_previous(
            &["--elevated".to_string()],
            false
        ));
        assert!(!launch_waits_for_previous(&[], true));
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
        assert_eq!((get("Boost mode").ac, get("Boost mode").dc), (1, 0));
        assert_eq!(get("CPU max E-cores %").ac, 100);
        assert_eq!(get("CPU max P-cores %").ac, 100);
        assert_eq!((get("EPP E-cores").ac, get("EPP E-cores").dc), (50, 75));
        assert_eq!((get("EPP P-cores").ac, get("EPP P-cores").dc), (50, 75));
        // Maximum keeps full boost and performance-biased EPP.
        let m = power_settings(Mode::Maximum, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        assert_eq!(gm("Boost mode").ac, 2);
        assert_eq!(gm("CPU max E-cores %").ac, 100);
        assert_eq!(gm("EPP E-cores").ac, 0);
        // Ramp policies: Maximum plugged in is IdealAggressive up and
        // Single down; Efficient on battery is Single up, Ideal down.
        // Rocket (2, straight to the extreme) is never used.
        for name in [
            "Perf increase policy E-cores",
            "Perf increase policy P-cores",
        ] {
            assert_eq!((gm(name).ac, gm(name).dc), (3, 0), "{name}");
            assert_eq!((get(name).ac, get(name).dc), (0, 1), "{name}");
        }
        for name in [
            "Perf decrease policy E-cores",
            "Perf decrease policy P-cores",
        ] {
            assert_eq!((gm(name).ac, gm(name).dc), (1, 0), "{name}");
            assert_eq!((get(name).ac, get(name).dc), (0, 0), "{name}");
        }
        for rows in [&s, &m] {
            for row in rows
                .iter()
                .filter(|x| x.name.contains("policy") && x.name.starts_with("Perf"))
            {
                assert_ne!(row.ac, 2, "{}", row.name);
                assert_ne!(row.dc, 2, "{}", row.name);
            }
        }
        // Ramp timing: the check interval stays in the fast documented
        // range, never a leftover seconds-long latency tweak, and no
        // increase or decrease spacing exceeds 60 ms in either mode.
        assert_eq!(
            (
                gm("Perf check interval ms").ac,
                gm("Perf check interval ms").dc
            ),
            (15, 30)
        );
        assert_eq!(
            (
                get("Perf check interval ms").ac,
                get("Perf check interval ms").dc
            ),
            (30, 30)
        );
        for name in ["Perf increase time E-cores", "Perf increase time P-cores"] {
            assert_eq!((gm(name).ac, gm(name).dc), (1, 1), "{name}");
            assert_eq!((get(name).ac, get(name).dc), (1, 2), "{name}");
        }
        for name in ["Perf decrease time E-cores", "Perf decrease time P-cores"] {
            assert_eq!((gm(name).ac, gm(name).dc), (2, 1), "{name}");
            assert_eq!((get(name).ac, get(name).dc), (1, 1), "{name}");
        }
        for rows in [&s, &m] {
            let check = rows
                .iter()
                .find(|x| x.name == "Perf check interval ms")
                .unwrap();
            assert!(check.ac <= 30 && check.dc <= 30);
            for row in rows.iter().filter(|x| {
                x.name.starts_with("Perf increase time") || x.name.starts_with("Perf decrease time")
            }) {
                assert!(row.ac * check.ac <= 60, "{}", row.name);
                assert!(row.dc * check.dc <= 60, "{}", row.name);
                assert!(!row.portable_only, "{}", row.name);
            }
        }
    }

    #[test]
    fn idle_thresholds_keep_hysteresis_and_bounds() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        let ge = |n: &str| e.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (
                gm("Idle promote threshold %").ac,
                gm("Idle promote threshold %").dc
            ),
            (60, 50)
        );
        assert_eq!(
            (
                gm("Idle demote threshold %").ac,
                gm("Idle demote threshold %").dc
            ),
            (40, 30)
        );
        assert_eq!(
            (
                ge("Idle promote threshold %").ac,
                ge("Idle promote threshold %").dc
            ),
            (50, 40)
        );
        assert_eq!(
            (
                ge("Idle demote threshold %").ac,
                ge("Idle demote threshold %").dc
            ),
            (30, 20)
        );
        for rows in [&m, &e] {
            let promote = rows
                .iter()
                .find(|x| x.name == "Idle promote threshold %")
                .unwrap();
            let demote = rows
                .iter()
                .find(|x| x.name == "Idle demote threshold %")
                .unwrap();
            assert!(!promote.portable_only && !demote.portable_only);
            assert_eq!(promote.ac, demote.ac + 20);
            assert_eq!(promote.dc, demote.dc + 20);
            assert!(promote.ac <= 60 && promote.dc <= 60);
            assert!(demote.ac >= 20 && demote.dc >= 20);
        }
    }

    #[test]
    fn parking_times_keep_unpark_fast_and_park_bounded() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        let ge = |n: &str| e.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (
                gm("Parking increase time").ac,
                gm("Parking increase time").dc
            ),
            (1, 2)
        );
        assert_eq!(
            (
                gm("Parking decrease time").ac,
                gm("Parking decrease time").dc
            ),
            (20, 10)
        );
        assert_eq!(
            (
                ge("Parking increase time").ac,
                ge("Parking increase time").dc
            ),
            (3, 3)
        );
        assert_eq!(
            (
                ge("Parking decrease time").ac,
                ge("Parking decrease time").dc
            ),
            (10, 5)
        );
        for rows in [&m, &e] {
            let check = rows
                .iter()
                .find(|x| x.name == "Perf check interval ms")
                .unwrap();
            let inc = rows
                .iter()
                .find(|x| x.name == "Parking increase time")
                .unwrap();
            let dec = rows
                .iter()
                .find(|x| x.name == "Parking decrease time")
                .unwrap();
            assert!(!inc.portable_only && !dec.portable_only);
            // Zero is never used, unparking is spaced at most 90 ms
            // apart, and parking waits 150 to 300 ms after a burst.
            assert!(inc.ac >= 1 && inc.dc >= 1);
            assert!(inc.ac * check.ac <= 90 && inc.dc * check.dc <= 90);
            assert!((150..=300).contains(&(dec.ac * check.ac)));
            assert!((150..=300).contains(&(dec.dc * check.dc)));
        }
    }

    #[test]
    fn parking_responsiveness_calls_cores_back_before_saturation() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        let ge = |n: &str| e.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (
                gm("Parking overutilization %").ac,
                gm("Parking overutilization %").dc
            ),
            (60, 75)
        );
        assert_eq!(
            (
                ge("Parking overutilization %").ac,
                ge("Parking overutilization %").dc
            ),
            (85, 85)
        );
        assert_eq!(
            (
                gm("Parking increase policy").ac,
                gm("Parking increase policy").dc
            ),
            (0, 0)
        );
        assert_eq!(
            (
                ge("Parking increase policy").ac,
                ge("Parking increase policy").dc
            ),
            (0, 3)
        );
        assert_eq!(
            (
                gm("Parking decrease policy").ac,
                gm("Parking decrease policy").dc
            ),
            (1, 1)
        );
        assert_eq!(
            (
                ge("Parking decrease policy").ac,
                ge("Parking decrease policy").dc
            ),
            (0, 0)
        );
        for rows in [&m, &e] {
            for name in [
                "Parking overutilization %",
                "Parking increase policy",
                "Parking decrease policy",
            ] {
                assert!(!rows.iter().find(|x| x.name == name).unwrap().portable_only);
            }
            let over = rows
                .iter()
                .find(|x| x.name == "Parking overutilization %")
                .unwrap();
            // Never the Power Saver 90 point, never below High 60.
            assert!((60..=85).contains(&over.ac) && (60..=85).contains(&over.dc));
            for name in ["Parking increase policy", "Parking decrease policy"] {
                let pol = rows.iter().find(|x| x.name == name).unwrap();
                // All possible cores (2) is never used either way.
                assert_ne!(pol.ac, 2);
                assert_ne!(pol.dc, 2);
            }
        }
    }

    #[test]
    fn short_threads_stay_snappy_without_waking_fast_cores_on_battery() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        let ge = |n: &str| e.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (
                gm("Short thread scheduling").ac,
                gm("Short thread scheduling").dc
            ),
            (2, 2)
        );
        assert_eq!(
            (
                ge("Short thread scheduling").ac,
                ge("Short thread scheduling").dc
            ),
            (2, 4)
        );
        // Long work still saves in Efficient; only short bursts differ.
        assert_eq!(
            (ge("Scheduling policy").ac, ge("Scheduling policy").dc),
            (4, 4)
        );
        for rows in [&m, &e] {
            for name in ["Scheduling policy", "Short thread scheduling"] {
                let row = rows.iter().find(|x| x.name == name).unwrap();
                assert!(!row.portable_only);
                // Preference only: exclusive 1/3 and leftover Automatic
                // 5 are never used, so no core class is shut out.
                assert!(matches!(row.ac, 2 | 4) && matches!(row.dc, 2 | 4));
            }
        }
    }

    #[test]
    fn woken_performance_cores_start_fast_except_efficient_on_battery() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let gm = m
            .iter()
            .find(|x| x.name == "P-core initial perf %")
            .unwrap();
        let ge = e
            .iter()
            .find(|x| x.name == "P-core initial perf %")
            .unwrap();
        assert_eq!((gm.ac, gm.dc), (100, 100));
        assert_eq!((ge.ac, ge.dc), (100, 50));
        for row in [gm, ge] {
            assert!(!row.portable_only);
            // Class-1 only: absent on non-hybrid CPUs, skipped there.
            assert!(row.class1);
            // Never below the Windows half-speed start, never over full.
            assert!((50..=100).contains(&row.ac) && (50..=100).contains(&row.dc));
        }
    }

    #[test]
    fn latency_hints_answer_input_without_full_spikes_on_battery() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let gm = |n: &str| m.iter().find(|x| x.name == n).unwrap();
        let ge = |n: &str| e.iter().find(|x| x.name == n).unwrap();
        assert_eq!(
            (
                gm("Latency hint E-cores %").ac,
                gm("Latency hint E-cores %").dc
            ),
            (99, 99)
        );
        assert_eq!(
            (
                gm("Latency hint P-cores %").ac,
                gm("Latency hint P-cores %").dc
            ),
            (99, 99)
        );
        assert_eq!(
            (
                ge("Latency hint E-cores %").ac,
                ge("Latency hint E-cores %").dc
            ),
            (99, 75)
        );
        assert_eq!(
            (
                ge("Latency hint P-cores %").ac,
                ge("Latency hint P-cores %").dc
            ),
            (99, 50)
        );
        for rows in [&m, &e] {
            for name in ["Latency hint E-cores %", "Latency hint P-cores %"] {
                let row = rows.iter().find(|x| x.name == name).unwrap();
                assert!(!row.portable_only);
                // Zero ignores latency hints entirely; never used.
                // Never above the Windows 99 either.
                assert!((50..=99).contains(&row.ac) && (50..=99).contains(&row.dc));
            }
            assert!(
                !rows
                    .iter()
                    .find(|x| x.name == "Latency hint E-cores %")
                    .unwrap()
                    .class1
            );
            assert!(
                rows.iter()
                    .find(|x| x.name == "Latency hint P-cores %")
                    .unwrap()
                    .class1
            );
        }
    }

    #[test]
    fn idle_time_check_spaces_idle_decisions_without_churn() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let gm = m.iter().find(|x| x.name == "Idle time check us").unwrap();
        let ge = e.iter().find(|x| x.name == "Idle time check us").unwrap();
        // Maximum plugged in: 30 ms, one scheduling quantum.
        // Everywhere else the Windows 50 ms default stands.
        assert_eq!((gm.ac, gm.dc), (30000, 50000));
        assert_eq!((ge.ac, ge.dc), (50000, 50000));
        for row in [gm, ge] {
            assert!(!row.portable_only);
            assert!(!row.class1);
            // Never faster than the quantum, never the 200 ms
            // leftover spacing that strands a core in deep idle.
            assert!((30000..=50000).contains(&row.ac));
            assert!((30000..=50000).contains(&row.dc));
        }
        // Absent on a system that does not expose it: skipped with a
        // reason, never permanent drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Idle time check us" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Idle time check us")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn latency_hint_epp_leans_to_performance_not_full_saving() {
        let cfg = Config::default();
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let get = |rows: &[PowerSetting], name: &str| {
            let r = rows.iter().find(|x| x.name == name).unwrap();
            (r.ac, r.dc)
        };
        // Maximum: fully to performance for the brief hint, both
        // classes, both sources.
        assert_eq!(get(&m, "Latency hint EPP E-cores %"), (0, 0));
        assert_eq!(get(&m, "Latency hint EPP P-cores %"), (0, 0));
        // Efficient: one step toward performance from the steady EPP
        // for efficient cores; performance cores on battery keep the
        // steady saving lean.
        assert_eq!(get(&e, "Latency hint EPP E-cores %"), (25, 50));
        assert_eq!(get(&e, "Latency hint EPP P-cores %"), (25, 75));
        for rows in [&m, &e] {
            for (hint, steady) in [
                ("Latency hint EPP E-cores %", "EPP E-cores"),
                ("Latency hint EPP P-cores %", "EPP P-cores"),
            ] {
                let h = rows.iter().find(|x| x.name == hint).unwrap();
                let s = rows.iter().find(|x| x.name == steady).unwrap();
                assert!(!h.portable_only);
                // The Windows 100 full-saving lean is never used, and
                // the hint never leans more to saving than steady.
                assert!(h.ac < 100 && h.dc < 100, "{hint}");
                assert!(h.ac <= s.ac && h.dc <= s.dc, "{hint} vs {steady}");
            }
            assert!(
                !rows
                    .iter()
                    .find(|x| x.name == "Latency hint EPP E-cores %")
                    .unwrap()
                    .class1
            );
            assert!(
                rows.iter()
                    .find(|x| x.name == "Latency hint EPP P-cores %")
                    .unwrap()
                    .class1
            );
        }
        // Absent on Windows 10 / no autonomous states: skipped with a
        // reason, never permanent drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Latency hint EPP E-cores %" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Latency hint EPP E-cores %")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn duty_cycling_stays_disabled_in_both_modes() {
        let cfg = Config::default();
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows.iter().find(|x| x.name == "Duty cycling").unwrap();
            // Disabled on both sources, as every built-in Windows
            // plan ships it, Power Saver included.
            assert_eq!((r.ac, r.dc), (0, 0), "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent on systems without the capability: skipped with a
        // reason, never permanent drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Duty cycling" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift.iter().any(|d| d.contains("Skipped: Duty cycling")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn device_idle_policy_follows_the_power_source() {
        let cfg = Config::default();
        // Maximum mirrors High performance (performance timeouts on
        // both sources); Efficient mirrors Balanced (performance
        // plugged in, conservation on battery). The Power saver
        // plugged-in conservation value is never used.
        let max_rows = power_settings(Mode::Maximum, &cfg);
        let r = max_rows
            .iter()
            .find(|x| x.name == "Device idle policy")
            .unwrap();
        assert_eq!((r.ac, r.dc), (0, 0));
        assert!(!r.portable_only);
        assert!(!r.class1);
        assert_eq!(r.subgroup, SUB_NONE);
        let eff_rows = power_settings(Mode::Efficient, &cfg);
        let r = eff_rows
            .iter()
            .find(|x| x.name == "Device idle policy")
            .unwrap();
        assert_eq!((r.ac, r.dc), (0, 1));
        // Absent row: skipped with a reason, never permanent drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Device idle policy" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Device idle policy")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn ahci_adaptive_idle_waits_before_slumber() {
        let cfg = Config::default();
        // Maximum: partial only plugged in (0), 1000 ms of true idle
        // before slumber on battery. Efficient: 100 ms on both
        // sources, so slumber saving arrives promptly but never on
        // every brief gap between I/O.
        let max_rows = power_settings(Mode::Maximum, &cfg);
        let r = max_rows
            .iter()
            .find(|x| x.name == "AHCI adaptive idle ms")
            .unwrap();
        assert_eq!((r.ac, r.dc), (0, 1000));
        assert!(!r.portable_only);
        assert!(!r.class1);
        assert_eq!(r.subgroup, SUB_DISK);
        let eff_rows = power_settings(Mode::Efficient, &cfg);
        let r = eff_rows
            .iter()
            .find(|x| x.name == "AHCI adaptive idle ms")
            .unwrap();
        assert_eq!((r.ac, r.dc), (100, 100));
        // Bounded in both modes: never near the 300000 ms maximum,
        // and Efficient always allows slumber where saving pays.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "AHCI adaptive idle ms")
                .unwrap();
            assert!(r.ac <= 1000 && r.dc <= 1000, "{mode:?}");
            if mode == Mode::Efficient {
                assert!(r.ac > 0 && r.dc > 0);
            }
        }
        // Absent on NVMe-only machines: skipped with a reason, never
        // permanent drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "AHCI adaptive idle ms" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: AHCI adaptive idle ms")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn usb_hub_suspend_waits_for_true_idle() {
        let cfg = Config::default();
        // Maximum: 5 s plugged in, 1 s on battery. Efficient: 1 s
        // plugged in, 100 ms on battery. A suspended upstream hub can
        // idle every device behind it, so no value is near-immediate,
        // and zero is never used: its meaning is disputed, so the
        // wait stays explicit and bounded in both modes.
        let max_rows = power_settings(Mode::Maximum, &cfg);
        let r = max_rows
            .iter()
            .find(|x| x.name == "USB hub suspend timeout ms")
            .unwrap();
        assert_eq!((r.ac, r.dc), (5000, 1000));
        assert!(!r.portable_only);
        assert!(!r.class1);
        assert_eq!(r.subgroup, SUB_USB);
        let eff_rows = power_settings(Mode::Efficient, &cfg);
        let r = eff_rows
            .iter()
            .find(|x| x.name == "USB hub suspend timeout ms")
            .unwrap();
        assert_eq!((r.ac, r.dc), (1000, 100));
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "USB hub suspend timeout ms")
                .unwrap();
            assert!(r.ac >= 100 && r.dc >= 100, "{mode:?}");
            assert!(r.ac <= 5000 && r.dc <= 5000, "{mode:?}");
            assert!(r.ac >= r.dc, "{mode:?}");
        }
        // Absent USB subgroup: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "USB hub suspend timeout ms" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: USB hub suspend timeout ms")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn autonomous_window_reacts_fast_only_where_power_is_free() {
        let cfg = Config::default();
        // Maximum: 10 ms plugged in, 30 ms on battery. Efficient:
        // 30 ms plugged in, 60 ms on battery. The window only ever
        // smooths brief spikes; it never reaches the seconds a
        // leftover tweak could set, and zero is never used.
        let max_rows = power_settings(Mode::Maximum, &cfg);
        let r = max_rows
            .iter()
            .find(|x| x.name == "Autonomous window us")
            .unwrap();
        assert_eq!((r.ac, r.dc), (10000, 30000));
        assert!(!r.portable_only);
        assert!(!r.class1);
        assert_eq!(r.subgroup, SUB_PROCESSOR);
        let eff_rows = power_settings(Mode::Efficient, &cfg);
        let r = eff_rows
            .iter()
            .find(|x| x.name == "Autonomous window us")
            .unwrap();
        assert_eq!((r.ac, r.dc), (30000, 60000));
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Autonomous window us")
                .unwrap();
            assert!(r.ac >= 10000 && r.dc >= 10000, "{mode:?}");
            assert!(r.ac <= 60000 && r.dc <= 60000, "{mode:?}");
            assert!(r.ac <= r.dc, "{mode:?}");
        }
        // Absent row (no CPPC v2): skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Autonomous window us" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Autonomous window us")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn idle_threshold_scaling_exact_except_efficient_battery() {
        let cfg = Config::default();
        // Maximum: scaling off both sources, thresholds exact.
        // Efficient: off plugged in, on battery the Power Saver
        // behaviour, deeper idle sooner at lower speeds.
        let max_rows = power_settings(Mode::Maximum, &cfg);
        let r = max_rows
            .iter()
            .find(|x| x.name == "Idle threshold scaling")
            .unwrap();
        assert_eq!((r.ac, r.dc), (0, 0));
        assert!(!r.portable_only);
        assert!(!r.class1);
        assert_eq!(r.subgroup, SUB_PROCESSOR);
        let eff_rows = power_settings(Mode::Efficient, &cfg);
        let r = eff_rows
            .iter()
            .find(|x| x.name == "Idle threshold scaling")
            .unwrap();
        assert_eq!((r.ac, r.dc), (0, 1));
        // Absent row: skipped with a reason, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Idle threshold scaling" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Idle threshold scaling")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn throttle_states_off_only_maximum_plugged_in_never_forced() {
        let cfg = Config::default();
        // Maximum: Off plugged in, Automatic on battery.
        // Efficient: Automatic on both sources, as Windows ships it.
        // Forced On (1) is never used in either mode.
        for (mode, want) in [(Mode::Maximum, (0, 2)), (Mode::Efficient, (2, 2))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Allow throttle states")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert_ne!(r.ac, 1, "{mode:?}");
            assert_ne!(r.dc, 1, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent row: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Allow throttle states" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Allow throttle states")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn parking_headroom_unparks_parallel_work_early_never_saver_point() {
        let cfg = Config::default();
        // Maximum: plain Windows 20 plugged in, provisioned 50 on
        // battery. Efficient: provisioned Balanced pair (50, 60).
        // The 80 Power Saver point and a near-100 leftover that
        // would forbid unparking are never used.
        for (mode, want) in [(Mode::Maximum, (20, 50)), (Mode::Efficient, (50, 60))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Parking headroom %")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac <= 60 && r.dc <= 60, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent row: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Parking headroom %" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Parking headroom %")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn parking_concurrency_keeps_regularly_needed_cores_awake() {
        let cfg = Config::default();
        // Higher threshold = more cores kept unparked. Maximum
        // (90, 75), Efficient (75, 50 observed Windows battery
        // value). 100 and near-zero aggressive parking never used.
        for (mode, want) in [(Mode::Maximum, (90, 75)), (Mode::Efficient, (75, 50))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Parking concurrency %")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(
                r.ac >= 50 && r.ac <= 90 && r.dc >= 50 && r.dc <= 90,
                "{mode:?}"
            );
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Parking concurrency %" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Parking concurrency %")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn parking_distribution_spreads_load_only_where_power_is_free() {
        let cfg = Config::default();
        // Lower threshold = more cores kept unparked. Maximum
        // (50, 75) spreads parallel work over a wider awake set;
        // Efficient (75, 90) concentrates it so the rest may
        // park. Zero and 100 extremes never used.
        for (mode, want) in [(Mode::Maximum, (50, 75)), (Mode::Efficient, (75, 90))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Parking distribution %")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(
                r.ac >= 50 && r.ac <= 90 && r.dc >= 50 && r.dc <= 90,
                "{mode:?}"
            );
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Maximum never concentrates more than Efficient on the
        // same source.
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let get = |rows: &[PowerSetting]| {
            let r = rows
                .iter()
                .find(|x| x.name == "Parking distribution %")
                .unwrap();
            (r.ac, r.dc)
        };
        assert!(get(&m).0 < get(&e).0 && get(&m).1 < get(&e).1);
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Parking distribution %" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Parking distribution %")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn latency_hint_unpark_keeps_cores_awake_for_input() {
        let cfg = Config::default();
        // Maximum (100, 50): every core unparked for the brief
        // hint plugged in, the Windows half on battery.
        // Efficient (50, 50): the Windows/provisioned half on
        // both sources. Zero never used, bounded 50-100.
        for (mode, want) in [(Mode::Maximum, (100, 50)), (Mode::Efficient, (50, 50))] {
            let rows = power_settings(mode, &cfg);
            for (name, class1) in [
                ("Latency hint unpark E-cores %", false),
                ("Latency hint unpark P-cores %", true),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(
                    r.ac >= 50 && r.ac <= 100 && r.dc >= 50 && r.dc <= 100,
                    "{mode:?} {name}"
                );
                assert!(!r.portable_only, "{name}");
                assert_eq!(r.class1, class1, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Maximum never keeps fewer cores awake for a hint than
        // Efficient on the same source.
        let m = power_settings(Mode::Maximum, &cfg);
        let e = power_settings(Mode::Efficient, &cfg);
        let get = |rows: &[PowerSetting]| {
            let r = rows
                .iter()
                .find(|x| x.name == "Latency hint unpark E-cores %")
                .unwrap();
            (r.ac, r.dc)
        };
        assert!(get(&m).0 > get(&e).0 && get(&m).1 >= get(&e).1);
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Latency hint unpark E-cores %" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Latency hint unpark E-cores %")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn idle_state_maximum_never_caps_deep_idle() {
        let cfg = Config::default();
        // Both modes (0, 0): zero is ignored by Windows, so no
        // cap on idle depth; thresholds govern actual depth.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Idle state maximum")
                .unwrap();
            assert_eq!((r.ac, r.dc), (0, 0), "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1, "{mode:?}");
            assert_eq!(r.subgroup, SUB_PROCESSOR, "{mode:?}");
            assert_eq!(r.setting, "9943e905-9a30-4ec1-9b99-44dd3b76f7a2");
        }
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Idle state maximum" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Idle state maximum")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn parked_perf_state_resumes_fast_only_where_power_is_free() {
        let cfg = Config::default();
        // Maximum (2, 0): Lightest plugged in, Windows No
        // Preference on battery. Efficient (0, 1): No
        // Preference plugged in, Deepest on battery.
        // Lightest never on battery, Deepest never plugged in.
        for (mode, want) in [(Mode::Maximum, (2, 0)), (Mode::Efficient, (0, 1))] {
            let rows = power_settings(mode, &cfg);
            for (name, class1) in [
                ("Parked perf state E-cores", false),
                ("Parked perf state P-cores", true),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(r.ac <= 2 && r.dc <= 2, "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert_eq!(r.class1, class1, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Parked perf state E-cores" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Parked perf state E-cores")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn smt_unpark_spreads_threads_only_in_maximum() {
        let cfg = Config::default();
        // Maximum (1, 1): Core per Thread on both sources.
        // Efficient (0, 0): the Windows Core group default.
        // Sequential (3), sibling-first packing, is never used.
        for (mode, want) in [(Mode::Maximum, (1, 1)), (Mode::Efficient, (0, 0))] {
            let rows = power_settings(mode, &cfg);
            let r = rows.iter().find(|x| x.name == "SMT unpark policy").unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac <= 1 && r.dc <= 1, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent on Windows 10: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "SMT unpark policy" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: SMT unpark policy")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn interrupt_steering_never_pins_interrupts_to_one_core() {
        let cfg = Config::default();
        // Maximum (1, 3): any processor plugged in, any unparked
        // processor on battery. Efficient (3, 2): any unparked
        // plugged in, any unparked with time delay on battery.
        // Default (0), lock routing (4) and pinning to processor
        // 0 or 1 (5, 6) are never used, so a leftover pin cannot
        // pile every device interrupt onto a single core.
        for (mode, want) in [(Mode::Maximum, (1, 3)), (Mode::Efficient, (3, 2))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Interrupt steering")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!((1..=3).contains(&r.ac), "{mode:?}");
            assert!((1..=3).contains(&r.dc), "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_INTSTEER);
        }
        // Absent row: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Interrupt steering" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Interrupt steering")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn wps_efficiency_score_stays_disabled_as_windows_ships_it() {
        let cfg = Config::default();
        // Both modes (0, 0): the WPS efficiency-score policy
        // stays disabled, the value Windows ships in every
        // built-in plan on both sources, so no leftover score
        // threshold reclassifies which cores count as
        // efficient or small against the scheduling and
        // parking policies. A nonzero score is never used.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "WPS efficiency score")
                .unwrap();
            assert_eq!((r.ac, r.dc), (0, 0), "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent row (Windows 10): skipped with a reason,
        // never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "WPS efficiency score" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: WPS efficiency score")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn ecore_floor_when_p_cores_wake_is_bounded_where_it_costs() {
        let cfg = Config::default();
        // Maximum (100, 50): the Windows full floor plugged
        // in, halved on battery. Efficient (50, 0): halved
        // plugged in, no floor on battery, the provisioned
        // value, so efficient cores follow their own load.
        // The 100 floor is used only for Maximum plugged in.
        for (mode, want) in [(Mode::Maximum, (100, 50)), (Mode::Efficient, (50, 0))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "E-core floor when P-cores wake %")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
            if mode == Mode::Efficient {
                assert!(r.ac < 100 && r.dc < 100);
            }
        }
        // Absent row: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "E-core floor when P-cores wake %" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: E-core floor when P-cores wake %")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn hetero_containment_stays_enabled_as_windows_ships_it() {
        let cfg = Config::default();
        // Guardrail (1, 1) in both modes: containment for
        // heterogeneous parking stays enabled as Windows
        // ships it in every built-in plan, so a leftover
        // disabled value never makes parking treat mixed
        // core classes as interchangeable.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Hetero containment")
                .unwrap();
            assert_eq!((r.ac, r.dc), (1, 1), "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent row (Windows 10): skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Hetero containment" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Hetero containment")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn containment_escape_thresholds_stay_at_windows_zero() {
        let cfg = Config::default();
        // Guardrail (0, 0) in both modes for both zones: the
        // important-utility bar for workload to leave the
        // efficiency zone, and then the hybrid zone, stays at
        // the value Windows ships in every built-in plan, so
        // a leftover raised threshold never pins busy work
        // away from the cores the scheduling policy chose.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            for name in [
                "Efficiency containment escape %",
                "Hybrid containment escape %",
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), (0, 0), "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert!(!r.class1, "{name}");
                assert!(!r.class2, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Absent rows (Windows 10): skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name.contains("containment escape") {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("containment escape"))
                .count(),
            2,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn containment_busy_thresholds_stay_at_windows_zero() {
        let cfg = Config::default();
        // Guardrail (0, 0) in both modes for both crosses: the
        // busy threshold for calculating the containment cross
        // from efficiency to hybrid, and from hybrid to no
        // containment, stays at the value Windows ships in
        // every built-in plan, so a leftover raised threshold
        // never holds workload in a zone until the cores are
        // far busier than the scheduling policy needs.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            for name in ["Efficiency containment busy %", "Hybrid containment busy %"] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), (0, 0), "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert!(!r.class1, "{name}");
                assert!(!r.class2, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Absent rows (Windows 10): skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name.contains("containment busy") {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("containment busy"))
                .count(),
            2,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn thread_arch_limits_stay_full_range() {
        let cfg = Config::default();
        // Guardrail full range in both modes: long- and
        // short-running threads may use architecture class
        // 0 to 255, as Windows ships in every built-in plan,
        // so a leftover narrowed range never bars a thread
        // kind from a whole core class against the
        // scheduling preferences, which only prefer.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            for (name, want) in [
                ("Long thread arch lower", (0, 0)),
                ("Long thread arch upper", (255, 255)),
                ("Short thread arch lower", (0, 0)),
                ("Short thread arch upper", (255, 255)),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert!(!r.class1, "{name}");
                assert!(!r.class2, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Absent rows (Windows 10): skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name.contains("thread arch") {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("thread arch"))
                .count(),
            4,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn restriction_count_stays_at_windows_zero() {
        let cfg = Config::default();
        // Guardrail zero in both modes, as Windows ships
        // in every built-in plan, so a leftover count
        // never restricts a thread QoS class against the
        // scheduling and parking policies.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Processor restriction count")
                .unwrap();
            assert_eq!((r.ac, r.dc), (0, 0), "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent row (Windows 10): skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Processor restriction count" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("restriction count"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn integrated_graphics_plan_follows_the_mode() {
        let cfg = Config::default();
        // Where the driver exposes an integrated graphics
        // power plan in the plan: 0 maximum battery life,
        // 1 balanced, 2 maximum performance. Maximum is
        // (2, 1), Efficient is (1, 0); maximum battery life
        // only in Efficient on battery, maximum performance
        // only in Maximum plugged in.
        for (mode, want) in [(Mode::Maximum, (2, 1)), (Mode::Efficient, (1, 0))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Integrated graphics plan")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_IGPU);
        }
        // Absent row (other integrated graphics or
        // discrete-only): skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Integrated graphics plan" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Integrated graphics"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn remote_files_sleep_protects_changed_work() {
        let cfg = Config::default();
        // Both values block automatic sleep over a remote
        // file changed since opening. Maximum is (0, 0),
        // Efficient is (0, 1): only Efficient on battery
        // lets unchanged remote files stop holding the
        // machine awake.
        for (mode, want) in [(Mode::Maximum, (0, 0)), (Mode::Efficient, (0, 1))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Remote files sleep")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_SLEEP);
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Remote files sleep" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Remote files"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn forced_shutdown_stays_off() {
        let cfg = Config::default();
        // Guardrail 0 in both modes on both sources: a button
        // shutdown, if one is ever configured, is normal and
        // lets apps save or prompt, never forced.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows.iter().find(|x| x.name == "Forced shutdown").unwrap();
            assert_eq!((r.ac, r.dc), (0, 0), "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_BUTTONS);
            // The buttons themselves still only sleep, so the
            // guardrail is inert until an action changes.
            let b = rows
                .iter()
                .find(|x| x.name == "Power button action")
                .unwrap();
            assert_eq!((b.ac, b.dc), (1, 1), "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Forced shutdown" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Forced shutdown"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn start_menu_power_button_shuts_down() {
        let cfg = Config::default();
        // Guardrail 2 (Shut down) in both modes on both
        // sources, never Sleep (0) or Hibernate (1): the
        // physical buttons only sleep, so this deliberate
        // click is the one real shutdown path and a
        // leftover value must not leave a machine believed
        // off merely sleeping in a bag.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Start menu power button")
                .unwrap();
            assert_eq!((r.ac, r.dc), (2, 2), "{mode:?}");
            assert!((0..=2).contains(&r.ac), "{mode:?}");
            assert!((0..=2).contains(&r.dc), "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_BUTTONS);
            assert_eq!(r.setting, "a7066653-8d6c-40a8-910e-a1f54b84c7e5");
            // The physical button still only sleeps, and
            // forced shutdown stays off, so this shutdown
            // is deliberate and normal, never accidental
            // or forced.
            let b = rows
                .iter()
                .find(|x| x.name == "Power button action")
                .unwrap();
            assert_eq!((b.ac, b.dc), (1, 1), "{mode:?}");
            let f = rows.iter().find(|x| x.name == "Forced shutdown").unwrap();
            assert_eq!((f.ac, f.dc), (0, 0), "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Start menu power button" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Start menu power button"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn disk_burst_ignore_is_bounded() {
        let cfg = Config::default();
        // Maximum ignores no disk activity on either
        // source, matching its never-spin-down timeout.
        // Efficient mirrors the Windows Balanced pair:
        // 0 plugged in, 30 on battery, never more, so a
        // leftover value of minutes or hours is capped.
        for (mode, want, timeout) in [
            (Mode::Maximum, (0, 0), (0, 0)),
            (Mode::Efficient, (0, 30), (600, 300)),
        ] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Disk burst ignore s")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac <= 30 && r.dc <= 30, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_DISK);
            let d = rows.iter().find(|x| x.name == "Disk timeout s").unwrap();
            assert_eq!((d.ac, d.dc), timeout, "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Disk burst ignore s" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Disk burst ignore"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn advanced_color_bias_follows_mode() {
        let cfg = Config::default();
        // Maximum: visual quality on both sources.
        // Efficient: visual quality plugged in, battery
        // life only on battery. Battery-life bias never
        // appears plugged in, in either mode.
        for (mode, want) in [(Mode::Maximum, (1, 1)), (Mode::Efficient, (1, 0))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Advanced Color quality bias")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert_eq!(r.ac, 1, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_VIDEO);
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Advanced Color quality bias" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Advanced Color"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn presence_dim_waits_before_dimming() {
        let cfg = Config::default();
        // Maximum: 30 s plugged in, 15 s on battery, so a
        // brief look away never dims work. Efficient: 15 s
        // plugged in, the Windows 5 s default on battery.
        // Zero, which stops the dimming entirely, and any
        // value under the Windows default are never used.
        for (mode, want) in [(Mode::Maximum, (30, 15)), (Mode::Efficient, (15, 5))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Presence dim after s")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac >= 5 && r.dc >= 5, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_PRESENCE);
        }
        // Absent row (no presence sensor): skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Presence dim after s" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Presence dim"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn presence_display_off_waits_past_the_dim() {
        let cfg = Config::default();
        // Maximum: 120 s plugged in, 60 s on battery.
        // Efficient: 60 s plugged in, 30 s on battery. The
        // display-off wait always lands well after the dim
        // timeout, so the screen dims as a warning first,
        // and zero is never used.
        for (mode, want) in [(Mode::Maximum, (120, 60)), (Mode::Efficient, (60, 30))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Presence display off after s")
                .unwrap();
            let dim = rows
                .iter()
                .find(|x| x.name == "Presence dim after s")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac > dim.ac && r.dc > dim.dc, "{mode:?}");
            assert!(r.ac >= 30 && r.dc >= 30, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert!(!r.class2);
            assert_eq!(r.subgroup, SUB_PRESENCE);
        }
        // Absent row (no presence sensor): skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Presence display off after s" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Presence display off"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn execution_requests_finish_but_never_hold_standby_forever() {
        let cfg = Config::default();
        // Maximum keeps the Windows pair: indefinite plugged
        // in, 300 s on battery. Efficient bounds the wait:
        // 600 s plugged in, 120 s on battery. Zero, which
        // disables execution-required requests, never used;
        // indefinite only Maximum plugged in.
        for (mode, want) in [
            (Mode::Maximum, (u32::MAX, 300)),
            (Mode::Efficient, (600, 120)),
        ] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Execution request timeout s")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac > 0 && r.dc >= 120, "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1 && !r.class2, "{mode:?}");
            assert_eq!(r.subgroup, SUB_IDLE_RESILIENCY, "{mode:?}");
        }
        // Absent row (no Modern Standby): skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Execution request timeout s" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Execution request"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn disk_power_ceiling_never_caps_active_storage() {
        let cfg = Config::default();
        // Both modes keep the Windows 100% ceiling on
        // both sources: active storage is never capped,
        // Efficient saves only when the disk is idle.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Disk maximum power %")
                .unwrap();
            assert_eq!((r.ac, r.dc), (100, 100), "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1 && !r.class2, "{mode:?}");
            assert_eq!(r.subgroup, SUB_DISK, "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Disk maximum power %" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Disk maximum power"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn disconnected_standby_stays_normal() {
        let cfg = Config::default();
        // Both modes keep the shipped Normal value on
        // both sources; Aggressive is never used.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Disconnected standby mode")
                .unwrap();
            assert_eq!((r.ac, r.dc), (0, 0), "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1 && !r.class2, "{mode:?}");
            assert_eq!(r.subgroup, SUB_NONE, "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Disconnected standby mode" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Disconnected standby"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn io_coalescing_never_defers_plugged_in_or_past_shipped_minute() {
        let cfg = Config::default();
        // Maximum (0, 10000), Efficient (0, 60000 shipped).
        for (mode, want) in [(Mode::Maximum, (0, 10000)), (Mode::Efficient, (0, 60000))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "IO coalescing timeout ms")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert_eq!(r.ac, 0, "{mode:?}");
            assert!(r.dc <= 60000, "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1 && !r.class2, "{mode:?}");
            assert_eq!(r.subgroup, SUB_IDLE_RESILIENCY, "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "IO coalescing timeout ms" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("IO coalescing"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn nvme_idle_background_work_on_ac_only() {
        let cfg = Config::default();
        // Both modes (1, 0): permissive plugged in as Windows
        // ships it, idle cap never exceeded on battery.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "NVMe idle background work")
                .unwrap();
            assert_eq!((r.ac, r.dc), (1, 0), "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1 && !r.class2, "{mode:?}");
            assert_eq!(r.subgroup, SUB_DISK, "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "NVMe idle background work" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("NVMe idle background"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn power_plan_type_stays_balanced_in_both_modes() {
        let cfg = Config::default();
        // Both modes (2, 2) Balanced personality: never
        // the High performance or Power saver label, so
        // derived defaults never fight the explicit
        // rows and Modern Standby stays allowed.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            let r = rows.iter().find(|x| x.name == "Power plan type").unwrap();
            assert_eq!((r.ac, r.dc), (2, 2), "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1 && !r.class2, "{mode:?}");
            assert_eq!(r.subgroup, SUB_NONE, "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Power plan type" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Power plan type"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn soft_park_latency_off_in_maximum_provisioned_in_efficient() {
        let cfg = Config::default();
        // Maximum (0, 0) soft parking disabled as Windows
        // ships it; Efficient (1000, 1000) provisioned point,
        // never above it.
        for (mode, want) in [(Mode::Maximum, (0, 0)), (Mode::Efficient, (1000, 1000))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Soft park latency us")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac <= 1000 && r.dc <= 1000, "{mode:?}");
            assert!(!r.portable_only, "{mode:?}");
            assert!(!r.class1 && !r.class2, "{mode:?}");
            assert_eq!(r.subgroup, SUB_PROCESSOR, "{mode:?}");
        }
        // Absent row: skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name == "Soft park latency us" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Soft park latency"))
                .count(),
            1,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn presence_away_acts_sooner_than_look_away() {
        let cfg = Config::default();
        // Away dim Maximum (15, 10), Efficient (10, 5);
        // away display off Maximum (60, 30), Efficient
        // (30, 15). Both land sooner than the inattentive
        // pair, dim still warns before dark, zero never.
        for (mode, dim_want, off_want) in [
            (Mode::Maximum, (15, 10), (60, 30)),
            (Mode::Efficient, (10, 5), (30, 15)),
        ] {
            let rows = power_settings(mode, &cfg);
            let get = |name: &str| rows.iter().find(|x| x.name == name).unwrap();
            let dim = get("Presence away dim after s");
            let off = get("Presence away display off after s");
            let look_dim = get("Presence dim after s");
            let look_off = get("Presence display off after s");
            assert_eq!((dim.ac, dim.dc), dim_want, "{mode:?}");
            assert_eq!((off.ac, off.dc), off_want, "{mode:?}");
            assert!(dim.ac < look_dim.ac && dim.dc <= look_dim.dc, "{mode:?}");
            assert!(off.ac < look_off.ac && off.dc < look_off.dc, "{mode:?}");
            assert!(off.ac > dim.ac && off.dc > dim.dc, "{mode:?}");
            assert!(dim.ac >= 5 && dim.dc >= 5, "{mode:?}");
            for r in [dim, off] {
                assert!(!r.portable_only);
                assert!(!r.class1);
                assert!(!r.class2);
                assert_eq!(r.subgroup, SUB_PRESENCE);
            }
        }
        // Absent rows (no presence sensor): skipped, never drift.
        let drift = power_drift(Mode::Efficient, &cfg, ChassisKind::Desktop, &|s| {
            if s.name.starts_with("Presence away") {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Presence away"))
                .count(),
            2,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn resource_priority_stays_at_windows_full() {
        let cfg = Config::default();
        // Guardrail 100 in both modes for all three core
        // classes, as Windows ships in every built-in
        // plan, so a leftover lowered value never
        // deprioritises a whole core class against the
        // scheduling and parking policies.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = power_settings(mode, &cfg);
            for (name, class1, class2) in [
                ("Resource priority E-cores %", false, false),
                ("Resource priority P-cores %", true, false),
                ("Resource priority class-2 cores %", false, true),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), (100, 100), "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert_eq!(r.class1, class1, "{name}");
                assert_eq!(r.class2, class2, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Absent rows (Windows 10): skipped, never drift.
        // The class-1 copy skips silently like every other
        // P-core copy; base and class-2 skip with a reason.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name.starts_with("Resource priority") {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(
            drift
                .iter()
                .filter(|d| d.contains("Skipped:") && d.contains("Resource priority"))
                .count(),
            2,
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn class2_cores_follow_the_same_floor_ceiling_and_preference() {
        let cfg = Config::default();
        // Windows 11 exposes a third processor efficiency class
        // with its own minimum state, maximum state and energy
        // preference copies. They follow the same values as the
        // other classes in both modes, so no core class keeps a
        // leftover floor, cap or preference that fights the mode:
        // floor 5/5, ceiling 100/100, preference Maximum (0, 25),
        // Efficient (50, 75), never pinned to 100.
        for (mode, epp) in [(Mode::Maximum, (0, 25)), (Mode::Efficient, (50, 75))] {
            let rows = power_settings(mode, &cfg);
            for (name, want) in [
                ("CPU min class-2 cores %", (5, 5)),
                ("CPU max class-2 cores %", (100, 100)),
                ("EPP class-2 cores", epp),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(r.class2, "{name}");
                assert!(!r.class1, "{name}");
                assert!(!r.portable_only, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
            // Exactly seven class-2 copies: floor, ceiling,
            // preference, frequency cap and resource priority
            // matching the other classes, plus the latency
            // hint performance and preference copies matching
            // the performance cores.
            assert_eq!(rows.iter().filter(|x| x.class2).count(), 7, "{mode:?}");
            for (base, class2) in [
                ("CPU min E-cores %", "CPU min class-2 cores %"),
                ("CPU max E-cores %", "CPU max class-2 cores %"),
                ("EPP E-cores", "EPP class-2 cores"),
                ("Freq cap E-cores MHz", "Freq cap class-2 cores MHz"),
            ] {
                let b = rows.iter().find(|x| x.name == base).unwrap();
                let c = rows.iter().find(|x| x.name == class2).unwrap();
                assert_eq!((b.ac, b.dc), (c.ac, c.dc), "{mode:?} {class2}");
            }
        }
        // Absent rows (Windows 10): skipped with a reason,
        // never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.class2 {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert_eq!(drift.len(), 7, "{drift:?}");
        assert!(
            drift.iter().all(|d| d.starts_with("Skipped: ")),
            "{drift:?}"
        );
        // The overlay snapshot cap is derived from the table:
        // every processor row in both overlays fits, so growing
        // the table can never make the validator reject the
        // app's own backup.
        let processor_rows = power_settings(Mode::Maximum, &cfg)
            .iter()
            .filter(|s| s.subgroup == SUB_PROCESSOR)
            .count();
        assert_eq!(overlay_snapshot_cap(), 2 * processor_rows);
        assert!(overlay_snapshot_cap() > 64);
    }

    #[test]
    fn class2_latency_hint_matches_performance_cores() {
        let cfg = Config::default();
        // Windows 11 exposes class-2 copies of the latency hint
        // performance (plain 50 in every built-in plan) and the
        // latency hint preference (plain 100, full saving). They
        // follow the performance-core values in both modes, so a
        // click or Enter press lifts the third core class with
        // the rest instead of leaving it at half speed leaning
        // fully to saving; Efficient on battery still does not
        // spike it.
        for (mode, perf, epp) in [
            (Mode::Maximum, (99, 99), (0, 0)),
            (Mode::Efficient, (99, 50), (25, 75)),
        ] {
            let rows = power_settings(mode, &cfg);
            for (name, want, pcore) in [
                (
                    "Latency hint class-2 cores %",
                    perf,
                    "Latency hint P-cores %",
                ),
                (
                    "Latency hint EPP class-2 cores %",
                    epp,
                    "Latency hint EPP P-cores %",
                ),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(r.class2, "{name}");
                assert!(!r.class1, "{name}");
                assert!(!r.portable_only, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
                let p = rows.iter().find(|x| x.name == pcore).unwrap();
                assert_eq!((r.ac, r.dc), (p.ac, p.dc), "{mode:?} {name}");
            }
            // Zero ignores hints and 100 leans fully to saving;
            // neither is ever used for the third class.
            let perf_row = rows
                .iter()
                .find(|x| x.name == "Latency hint class-2 cores %")
                .unwrap();
            assert!((50..=99).contains(&perf_row.ac) && (50..=99).contains(&perf_row.dc));
            let epp_row = rows
                .iter()
                .find(|x| x.name == "Latency hint EPP class-2 cores %")
                .unwrap();
            assert!(epp_row.ac < 100 && epp_row.dc < 100);
        }
    }

    #[test]
    fn utility_distribution_off_only_for_maximum_plugged_in() {
        let cfg = Config::default();
        // Maximum (0, 1): disabled plugged in, so bursty work
        // that shifts across processors is not under-read by
        // the even-spread prediction; enabled on battery, so
        // steady work still lowers requested frequencies.
        // Efficient (1, 1): enabled on both sources, where
        // steady-state saving is the point. Only the boolean
        // values are ever used.
        for (mode, want) in [(Mode::Maximum, (0, 1)), (Mode::Efficient, (1, 1))] {
            let rows = power_settings(mode, &cfg);
            let r = rows
                .iter()
                .find(|x| x.name == "Utility distribution")
                .unwrap();
            assert_eq!((r.ac, r.dc), want, "{mode:?}");
            assert!(r.ac <= 1 && r.dc <= 1, "{mode:?}");
            assert!(!r.portable_only);
            assert!(!r.class1);
            assert_eq!(r.subgroup, SUB_PROCESSOR);
        }
        // Absent row: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Utility distribution" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Utility distribution")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn cache_unpark_spreads_plugged_in_and_packs_on_battery_efficient() {
        let cfg = Config::default();
        // Maximum (1, 1): round robin among L2 modules and LLC
        // complexes on both sources, the provisioned High
        // performance module pair. Efficient (1, 2): round robin
        // plugged in, sequential on battery, the provisioned
        // Balanced module pair. No-preference (0) is never left
        // in place, so a leftover value cannot pack returning
        // threads into one cache domain in Maximum.
        for (mode, want) in [(Mode::Maximum, (1, 1)), (Mode::Efficient, (1, 2))] {
            let rows = power_settings(mode, &cfg);
            for name in ["Module unpark policy", "Complex unpark policy"] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(r.ac >= 1 && r.dc >= 1, "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert!(!r.class1, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Absent on Windows 10: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Module unpark policy" || s.name == "Complex unpark policy" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        for name in ["Module unpark policy", "Complex unpark policy"] {
            assert!(
                drift
                    .iter()
                    .any(|d| d.contains(&format!("Skipped: {name}"))),
                "{drift:?}"
            );
        }
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn perf_history_never_averages_a_burst_away() {
        let cfg = Config::default();
        // Maximum (1, 1): latest interval only, as Windows ships.
        // Efficient (1, 3): three intervals averaged on battery.
        // The averaged window (history x check interval) never
        // exceeds 90 ms, so a leftover count of 128 intervals,
        // almost four seconds of history, is never left in place.
        for (mode, want) in [(Mode::Maximum, (1, 1)), (Mode::Efficient, (1, 3))] {
            let rows = power_settings(mode, &cfg);
            let check = rows
                .iter()
                .find(|x| x.name == "Perf check interval ms")
                .unwrap();
            for (name, class1) in [
                ("Perf history E-cores", false),
                ("Perf history P-cores", true),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(r.ac >= 1 && r.dc >= 1, "{mode:?} {name}");
                assert!(r.ac * check.ac <= 90, "{mode:?} {name}");
                assert!(r.dc * check.dc <= 90, "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert_eq!(r.class1, class1, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Absent base row: skipped with a reason, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "Perf history E-cores" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        assert!(
            drift
                .iter()
                .any(|d| d.contains("Skipped: Perf history E-cores")),
            "{drift:?}"
        );
        assert!(!drift.iter().any(|d| d.starts_with("Drift:")), "{drift:?}");
    }

    #[test]
    fn pcore_count_spacing_returns_fast_and_holds_briefly() {
        let cfg = Config::default();
        // Unpark spacing: Maximum (1, 1) as Windows ships, Efficient
        // (1, 2). Park spacing: Maximum (20, 10), Efficient (10, 5),
        // matching the general parking hold in milliseconds. The
        // unpark wait never exceeds 60 ms and the park hold never
        // exceeds 300 ms, so a leftover count of 100 intervals is
        // never left in place in either direction.
        for (mode, inc, dec) in [
            (Mode::Maximum, (1, 1), (20, 10)),
            (Mode::Efficient, (1, 2), (10, 5)),
        ] {
            let rows = power_settings(mode, &cfg);
            let check = rows
                .iter()
                .find(|x| x.name == "Perf check interval ms")
                .unwrap();
            for (name, want, cap_ms) in [
                ("P-core unpark spacing", inc, 60),
                ("P-core park spacing", dec, 300),
            ] {
                let r = rows.iter().find(|x| x.name == name).unwrap();
                assert_eq!((r.ac, r.dc), want, "{mode:?} {name}");
                assert!(r.ac >= 1 && r.dc >= 1, "{mode:?} {name}");
                assert!(r.ac * check.ac <= cap_ms, "{mode:?} {name}");
                assert!(r.dc * check.dc <= cap_ms, "{mode:?} {name}");
                assert!(!r.portable_only, "{name}");
                assert!(r.class1, "{name}");
                assert_eq!(r.subgroup, SUB_PROCESSOR, "{name}");
            }
        }
        // Absent rows (non-hybrid CPU): skipped, never drift.
        let drift = power_drift(Mode::Maximum, &cfg, ChassisKind::Laptop, &|s| {
            if s.name == "P-core unpark spacing" || s.name == "P-core park spacing" {
                None
            } else {
                Some((s.ac, s.dc))
            }
        });
        // Class-1 copies absent on a non-hybrid CPU are never drift.
        assert!(drift.is_empty(), "{drift:?}");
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
        assert!(class1.contains(&"Perf increase P-cores %"));
        assert!(class1.contains(&"Perf decrease P-cores %"));
        assert!(class1.contains(&"Perf increase policy P-cores"));
        assert!(class1.contains(&"Perf decrease policy P-cores"));
        assert!(class1.contains(&"Perf increase time P-cores"));
        assert!(class1.contains(&"Perf decrease time P-cores"));
        assert!(class1.contains(&"P-core initial perf %"));
        assert!(class1.contains(&"Latency hint P-cores %"));
        assert!(class1.contains(&"Latency hint EPP P-cores %"));
        assert!(class1.contains(&"Latency hint unpark P-cores %"));
        assert!(class1.contains(&"Parked perf state P-cores"));
        assert!(class1.contains(&"Perf history P-cores"));
        assert!(class1.contains(&"P-core unpark spacing"));
        assert!(class1.contains(&"P-core park spacing"));
        // The base (class-0) rows must not be marked class-1.
        assert!(
            !s.iter()
                .find(|x| x.name == "CPU max E-cores %")
                .unwrap()
                .class1
        );
        // Exactly twenty-one class-1 copies, all in the
        // processor subgroup.
        assert_eq!(class1.len(), 21);
        for row in s.iter().filter(|x| x.class1) {
            assert_eq!(row.subgroup, SUB_PROCESSOR, "{}", row.name);
        }
    }

    #[test]
    fn game_mode_and_dvr_same_hags_never_forced() {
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
            assert!(!w.iter().any(|x| x.value == "HwSchMode"));
            assert_eq!(find(&w, "GameDVR_Enabled").val, Some(RegVal::Dword(0)));
            assert_eq!(find(&w, "AppCaptureEnabled").val, Some(RegVal::Dword(0)));
            assert!(!w.iter().any(|x| x.value == "AllowGameDVR"));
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
        let d = diagnostic(&hw, &Config::default(), None, None, &[], "2026-01-01 10:00");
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
            cpu_vendor("13th Gen Intel(R) Core(TM) i7-13700H"),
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
            "Lid open action",
            "Plan brightness %",
            "Dim display after s",
            "Dimmed brightness %",
            "Adaptive brightness",
            "Energy Saver threshold %",
            "Energy Saver brightness %",
            "Low battery level %",
            "Reserve battery level %",
            "Critical battery action",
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
            "Power button action",
            "Sleep button action",
            "Start menu power button",
            "Lock screen timeout s",
            "AHCI link power",
            "Allow standby states",
            "Adaptive display timeout",
            "Allow display requests",
            "Allow system requests",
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
            assert_eq!(rows.len(), 152, "{kind:?}");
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
    fn verify_rows_parse_every_emitted_shape() {
        let lines: Vec<String> = [
            "CPU max: AC=100 DC=100 OK",
            "CPU min: intended AC=5 DC=5, actual AC=5 DC=10",
            "Parking: intended AC=100 DC=100, corrected to AC=100 DC=100",
            "Registry GameDVR: readback does not match the written value",
            "P-core max: absent on this system, skipped",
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
            short_cpu_name("13th Gen Intel(R) Core(TM) i7-13700H"),
            "i7-13700H"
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
            short_gpu_name("NVIDIA GeForce RTX 4070 Ti Laptop GPU"),
            "RTX 4070 Ti"
        );
        assert_eq!(
            short_gpu_name("NVIDIA GeForce RTX 4070 Laptop GPU"),
            "RTX 4070"
        );
        assert_eq!(short_gpu_name("AMD Radeon RX 6700M"), "RX 6700M");
        assert_eq!(short_gpu_name("Intel(R) Iris(R) Xe Graphics"), "Iris Xe");
        assert_eq!(short_gpu_name("Intel(R) UHD Graphics"), "UHD");
        for name in [
            short_cpu_name("13th Gen Intel(R) Core(TM) i7-13700H"),
            short_gpu_name("NVIDIA GeForce RTX 4070 Ti Laptop GPU"),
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
            .map(|w| (w.hive.clone(), w.key.clone(), w.value.clone()))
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
        let pts = graph_points_hold(&b, 60.0, GRAPH_WINDOW_SECS, 30.0, 1.0);
        assert!(pts.len() > 100);
        assert!((pts.first().unwrap().0 - 0.0).abs() < 0.01);
        assert!((pts.last().unwrap().0 - 1.0).abs() < 0.001);
        // Half a second later (no new sample) every point has scrolled
        // left by exactly dt/window: smooth motion between samples.
        let pts2 = graph_points_hold(&b, 60.5, GRAPH_WINDOW_SECS, 30.0, 4.5);
        let shift = pts[11].0 - pts2[11].0;
        assert!((shift - (0.5 / 60.0) as f32).abs() < 0.002, "shift {shift}");
        assert!((pts2.last().unwrap().0 - 1.0).abs() < 0.001, "head held");
        // Early session: few samples, line still ends at the right edge.
        let mut early = SampleBuffer::new(480);
        early.push(0.0, 5.0);
        early.push(0.5, 6.0);
        let pts = graph_points_hold(&early, 1.0, GRAPH_WINDOW_SECS, 30.0, 1.0);
        assert_eq!(pts.len(), 3);
        assert!((pts.last().unwrap().0 - 1.0).abs() < 0.001);
        assert!(graph_points_hold(&SampleBuffer::new(8), 10.0, 60.0, 30.0, 1.0).is_empty());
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
    fn mode_card_lines_maximum_match_power_table() {
        // Maximum AC: boost 2 (aggressive), EPP 0, parking min 100.
        let max = mode_card_lines(Mode::Maximum, false, true, Some(240), &Config::default());
        assert!(max[0].contains("EPP 0 on AC"));
        assert!(max[1].contains("No core parking on AC"));
        assert!(max[2].starts_with("240 Hz"));
        assert!(max[2].contains("never sleep on AC"));
        // A chosen Maximum sleep timer replaces the never claim.
        let cfg = Config {
            maximum_standby_minutes: 60,
            ..Default::default()
        };
        let max = mode_card_lines(Mode::Maximum, false, true, Some(240), &cfg);
        assert!(max[2].contains("sleep after 60 min on AC"));
        assert!(max[3].contains("never forced"));
    }

    #[test]
    fn mode_card_lines_efficient_portable_match_power_table() {
        // Efficient portable DC: boost 0, EPP 75, Energy Saver from 50.
        let eff = mode_card_lines(Mode::Efficient, false, true, Some(120), &Config::default());
        assert!(eff[0].contains("Boost off on battery, EPP 75"));
        assert!(eff[1].contains("P-cores park first, screen 120 Hz"));
        assert!(eff[2].contains("50%"));
        // A chosen level replaces the default claim.
        let cfg = Config {
            efficient_energy_saver_percent: 30,
            ..Default::default()
        };
        let eff = mode_card_lines(Mode::Efficient, false, true, Some(120), &cfg);
        assert!(eff[2].contains("30%"));
    }

    #[test]
    fn settings_presets_are_safe_scoped_and_named_honestly() {
        // Defaults are the Everyday preset, exactly.
        assert_eq!(
            SettingsPreset::matching(&Config::default()),
            Some(SettingsPreset::Everyday)
        );
        for preset in SettingsPreset::ALL {
            // A preset changes only its numeric values: lists, switches
            // and unknown fields survive untouched.
            let mut cfg = Config {
                apply_browser_policies: false,
                check_updates: false,
                useful_startup_apps: vec!["KeepMe".into()],
                ..Default::default()
            };
            cfg.extra.insert("future".into(), toml::Value::Integer(7));
            preset.apply_to(&mut cfg);
            assert!(!cfg.apply_browser_policies && !cfg.check_updates);
            assert_eq!(cfg.useful_startup_apps, ["KeepMe"]);
            assert_eq!(cfg.extra.get("future"), Some(&toml::Value::Integer(7)));
            // Every preset validates clean and warns about nothing.
            let mut checked = cfg.clone();
            assert!(checked.validate().is_empty(), "{} clamped", preset.label());
            assert!(cfg.warnings().is_empty(), "{} warns", preset.label());
            assert_eq!(SettingsPreset::matching(&cfg), Some(preset));
            // Battery never brighter than plugged in, in either mode.
            assert!(cfg.maximum_brightness_battery <= cfg.maximum_brightness);
            assert!(cfg.efficient_brightness <= cfg.efficient_brightness_plugged);
            // Tweaking one value afterwards makes it Custom.
            cfg.efficient_monitor_minutes += 1;
            assert_eq!(SettingsPreset::matching(&cfg), None);
        }
        // Travel really is the battery-first set, Desk the plugged-in one.
        let mut travel = Config::default();
        SettingsPreset::Travel.apply_to(&mut travel);
        assert!(travel.efficient_brightness < Config::default().efficient_brightness);
        assert_eq!(travel.efficient_energy_saver_percent, 50);
        assert_eq!(travel.low_battery_warning_percent, 20);
        assert_eq!(travel.maximum_energy_saver_percent, 30);
        let mut desk = Config::default();
        SettingsPreset::Desk.apply_to(&mut desk);
        assert!(desk.maximum_standby_minutes > 0);
        assert!(desk.efficient_standby_minutes > Config::default().efficient_standby_minutes);
        // Present keeps the screen on plugged in but never gives up
        // the battery guardrails: Maximum battery timers stay at the
        // 30/10 ceiling, Efficient battery timers stay bounded, and
        // the warning moves earlier, never later.
        let mut present = Config::default();
        SettingsPreset::Present.apply_to(&mut present);
        assert_eq!(
            (
                present.maximum_standby_minutes,
                present.maximum_monitor_minutes
            ),
            (0, 0)
        );
        assert_eq!(
            (
                present.maximum_standby_battery_minutes,
                present.maximum_monitor_battery_minutes
            ),
            (30, 10)
        );
        assert!(present.efficient_standby_minutes <= 30);
        assert!(present.efficient_monitor_minutes <= 15);
        assert!(present.efficient_standby_plugged_minutes > present.efficient_standby_minutes);
        assert!(
            present.low_battery_warning_percent > Config::default().low_battery_warning_percent
        );
    }

    #[test]
    fn efficient_energy_saver_level_is_bounded_and_dc_only() {
        // Default: half charge, exactly the old Efficient table; the
        // Maximum guard stays at its own 20% default whatever Efficient chooses.
        let cfg = Config::default();
        assert_eq!(cfg.efficient_energy_saver_percent, 50);
        let get = |mode: Mode, cfg: &Config| {
            power_settings(mode, cfg)
                .into_iter()
                .find(|x| x.name == "Energy Saver threshold %")
                .unwrap()
        };
        assert_eq!(
            (get(Mode::Efficient, &cfg).ac, get(Mode::Efficient, &cfg).dc),
            (0, 50)
        );
        assert_eq!(
            (get(Mode::Maximum, &cfg).ac, get(Mode::Maximum, &cfg).dc),
            (0, 20)
        );

        // A chosen preset applies on battery only, never on AC.
        let (cfg, notes) = Config::from_toml("efficient_energy_saver_percent = 30\n").unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            (get(Mode::Efficient, &cfg).ac, get(Mode::Efficient, &cfg).dc),
            (0, 30)
        );
        assert_eq!(get(Mode::Maximum, &cfg).dc, 20);

        // Never (0) and Always (100) are clamped into the preset range,
        // with the correction named.
        let (cfg, notes) = Config::from_toml("efficient_energy_saver_percent = 0\n").unwrap();
        assert_eq!(cfg.efficient_energy_saver_percent, 10);
        assert_eq!(notes.len(), 1);
        let (cfg, notes) = Config::from_toml("efficient_energy_saver_percent = 100\n").unwrap();
        assert_eq!(cfg.efficient_energy_saver_percent, 50);
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn maximum_energy_saver_guard_level_is_bounded_and_dc_only() {
        let get = |mode: Mode, cfg: &Config| {
            power_settings(mode, cfg)
                .into_iter()
                .find(|x| x.name == "Energy Saver threshold %")
                .unwrap()
        };
        // Default 20% on battery only, exactly the old fixed guard.
        let cfg = Config::default();
        assert_eq!(cfg.maximum_energy_saver_percent, 20);
        assert_eq!(
            (get(Mode::Maximum, &cfg).ac, get(Mode::Maximum, &cfg).dc),
            (0, 20)
        );
        // A chosen level moves Maximum only; Efficient never follows.
        let (cfg, notes) = Config::from_toml("maximum_energy_saver_percent = 30\n").unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            (get(Mode::Maximum, &cfg).ac, get(Mode::Maximum, &cfg).dc),
            (0, 30)
        );
        assert_eq!(get(Mode::Efficient, &cfg).dc, 50);
        // Never (0) and an early 50% both clamp into 10-30%, named.
        let (cfg, notes) = Config::from_toml("maximum_energy_saver_percent = 0\n").unwrap();
        assert_eq!(cfg.maximum_energy_saver_percent, 10);
        assert_eq!(notes.len(), 1);
        let (cfg, notes) = Config::from_toml("maximum_energy_saver_percent = 50\n").unwrap();
        assert_eq!(cfg.maximum_energy_saver_percent, 30);
        assert_eq!(notes.len(), 1);
        // Maximum saving earlier than Efficient is named a likely
        // mistake; defaults warn about nothing.
        assert!(Config::default().warnings().is_empty());
        let cfg = Config {
            maximum_energy_saver_percent: 30,
            efficient_energy_saver_percent: 10,
            ..Default::default()
        };
        assert!(
            cfg.warnings()
                .iter()
                .any(|x| x.contains("earlier than Efficient")),
            "{:?}",
            cfg.warnings()
        );
    }

    #[test]
    fn efficient_timers_are_chosen_per_power_source() {
        let get = |cfg: &Config, name: &str| {
            power_settings(Mode::Efficient, cfg)
                .into_iter()
                .find(|x| x.name == name)
                .unwrap()
        };
        // Defaults keep the old derived pair exactly.
        let cfg = Config::default();
        assert_eq!(
            (
                cfg.efficient_standby_plugged_minutes,
                cfg.efficient_monitor_plugged_minutes
            ),
            (30, 10)
        );
        let s = get(&cfg, "Standby timeout s");
        assert_eq!((s.ac, s.dc), (1800, 900));
        let s = get(&cfg, "Monitor timeout s");
        assert_eq!((s.ac, s.dc), (600, 300));

        // A chosen plugged-in pair moves AC only; battery and the
        // Maximum guardrails never follow it, hibernate follows AC.
        let (cfg, notes) = Config::from_toml(
            "efficient_standby_plugged_minutes = 60\nefficient_monitor_plugged_minutes = 20\n",
        )
        .unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let s = get(&cfg, "Standby timeout s");
        assert_eq!((s.ac, s.dc), (3600, 900));
        let s = get(&cfg, "Monitor timeout s");
        assert_eq!((s.ac, s.dc), (1200, 300));
        let s = get(&cfg, "Hibernate timeout s");
        assert_eq!(s.ac, 5400);

        // Old configs derive plugged-in exactly as the old table did:
        // battery timer floored at 30 sleep / 10 screen, no notes.
        let (cfg, notes) =
            Config::from_toml("efficient_standby_minutes = 45\nefficient_monitor_minutes = 20\n")
                .unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            (
                cfg.efficient_standby_plugged_minutes,
                cfg.efficient_monitor_plugged_minutes
            ),
            (45, 20)
        );
        let (cfg, notes) =
            Config::from_toml("efficient_standby_minutes = 10\nefficient_monitor_minutes = 3\n")
                .unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            (
                cfg.efficient_standby_plugged_minutes,
                cfg.efficient_monitor_plugged_minutes
            ),
            (30, 10)
        );

        // Never (0) and over-cap values clamp with the correction
        // named: Efficient always ends idle time in sleep.
        let (cfg, notes) = Config::from_toml(
            "efficient_standby_plugged_minutes = 0\nefficient_monitor_plugged_minutes = 9999\n",
        )
        .unwrap();
        assert_eq!(cfg.efficient_standby_plugged_minutes, 1);
        assert_eq!(cfg.efficient_monitor_plugged_minutes, 120);
        assert_eq!(notes.len(), 2);

        // Likely mistakes are named, defaults warn about nothing.
        assert!(Config::default().warnings().is_empty());
        let cfg = Config {
            efficient_standby_plugged_minutes: 10,
            efficient_monitor_plugged_minutes: 20,
            ..Default::default()
        };
        let w = cfg.warnings();
        assert!(
            w.iter().any(|x| x.contains("plugged in is longer")),
            "{w:?}"
        );
        assert!(
            w.iter().any(|x| x.contains("shorter than on battery")),
            "{w:?}"
        );
    }

    #[test]
    fn maximum_battery_timers_only_ever_end_idle_sooner() {
        let get = |cfg: &Config, name: &str| {
            power_settings(Mode::Maximum, cfg)
                .into_iter()
                .find(|x| x.name == name)
                .unwrap()
        };
        // Defaults are the old fixed guardrail exactly, and an old
        // config without the fields keeps them with no notes.
        let cfg = Config::default();
        assert_eq!(
            (
                cfg.maximum_standby_battery_minutes,
                cfg.maximum_monitor_battery_minutes
            ),
            (30, 10)
        );
        let (cfg, notes) = Config::from_toml("maximum_standby_minutes = 60\n").unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            (
                cfg.maximum_standby_battery_minutes,
                cfg.maximum_monitor_battery_minutes
            ),
            (30, 10)
        );

        // A chosen sooner pair moves battery only; plugged in and
        // Efficient never follow it, dim still precedes blank, and
        // hibernate keeps its one-hour floor on battery.
        let (cfg, notes) = Config::from_toml(
            "maximum_standby_battery_minutes = 15\nmaximum_monitor_battery_minutes = 5\n",
        )
        .unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let s = get(&cfg, "Standby timeout s");
        assert_eq!((s.ac, s.dc), (0, 900));
        let s = get(&cfg, "Monitor timeout s");
        assert_eq!((s.ac, s.dc), (0, 300));
        assert_eq!(get(&cfg, "Dim display after s").dc, 150);
        assert_eq!(get(&cfg, "Hibernate timeout s").dc, 3600);
        let e = power_settings(Mode::Efficient, &cfg);
        let standby = e.iter().find(|x| x.name == "Standby timeout s").unwrap();
        assert_eq!((standby.ac, standby.dc), (1800, 900));

        // Later than the guardrail and never (0) both clamp back
        // inside it, with the correction named.
        let (cfg, notes) = Config::from_toml(
            "maximum_standby_battery_minutes = 240\nmaximum_monitor_battery_minutes = 60\n",
        )
        .unwrap();
        assert_eq!(
            (
                cfg.maximum_standby_battery_minutes,
                cfg.maximum_monitor_battery_minutes
            ),
            (30, 10)
        );
        assert_eq!(notes.len(), 2);
        let (cfg, notes) = Config::from_toml(
            "maximum_standby_battery_minutes = 0\nmaximum_monitor_battery_minutes = 0\n",
        )
        .unwrap();
        assert_eq!(
            (
                cfg.maximum_standby_battery_minutes,
                cfg.maximum_monitor_battery_minutes
            ),
            (5, 1)
        );
        assert_eq!(notes.len(), 2);

        // Screen longer than sleep on battery is named a likely
        // mistake; defaults warn about nothing.
        assert!(Config::default().warnings().is_empty());
        let cfg = Config {
            maximum_standby_battery_minutes: 5,
            maximum_monitor_battery_minutes: 10,
            ..Default::default()
        };
        assert!(
            cfg.warnings()
                .iter()
                .any(|w| w.contains("on battery is longer")),
            "{:?}",
            cfg.warnings()
        );
    }

    #[test]
    fn low_battery_warning_level_only_ever_warns_earlier() {
        // Default 10% in both modes, exactly the old fixed table, with
        // the reserve and critical steps fixed below it.
        let get = |mode: Mode, cfg: &Config, name: &str| {
            power_settings(mode, cfg)
                .into_iter()
                .find(|x| x.name == name)
                .unwrap()
        };
        let cfg = Config::default();
        assert_eq!(cfg.low_battery_warning_percent, 10);
        for mode in [Mode::Maximum, Mode::Efficient] {
            let low = get(mode, &cfg, "Low battery level %");
            assert_eq!((low.ac, low.dc), (10, 10), "{mode:?}");
        }

        // A chosen earlier warning applies in both modes; reserve and
        // critical never move, and the ladder stays ordered.
        let (cfg, notes) = Config::from_toml("low_battery_warning_percent = 20\n").unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        for mode in [Mode::Maximum, Mode::Efficient] {
            assert_eq!(get(mode, &cfg, "Low battery level %").dc, 20, "{mode:?}");
            assert_eq!(get(mode, &cfg, "Reserve battery level %").dc, 7, "{mode:?}");
            assert_eq!(
                get(mode, &cfg, "Critical battery level %").dc,
                5,
                "{mode:?}"
            );
        }

        // Later than 10% and earlier than 30% are both clamped, with
        // the correction named: never a later warning than before.
        let (cfg, notes) = Config::from_toml("low_battery_warning_percent = 5\n").unwrap();
        assert_eq!(cfg.low_battery_warning_percent, 10);
        assert_eq!(notes.len(), 1);
        let (cfg, notes) = Config::from_toml("low_battery_warning_percent = 90\n").unwrap();
        assert_eq!(cfg.low_battery_warning_percent, 30);
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn efficient_idle_dim_level_is_bounded_and_never_brightens() {
        let get = |mode: Mode, cfg: &Config| {
            power_settings(mode, cfg)
                .into_iter()
                .find(|x| x.name == "Dimmed brightness %")
                .unwrap()
        };
        // Default 40% keeps the old Efficient table exactly; Maximum
        // stays 50/50 and plugged-in Efficient stays 50.
        let cfg = Config::default();
        assert_eq!(cfg.efficient_dimmed_brightness_percent, 40);
        assert_eq!(
            (get(Mode::Efficient, &cfg).ac, get(Mode::Efficient, &cfg).dc),
            (50, 40)
        );
        assert_eq!(
            (get(Mode::Maximum, &cfg).ac, get(Mode::Maximum, &cfg).dc),
            (50, 50)
        );

        // A chosen level applies on Efficient battery only.
        let (cfg, notes) = Config::from_toml("efficient_dimmed_brightness_percent = 25\n").unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(get(Mode::Efficient, &cfg).dc, 25);
        assert_eq!(get(Mode::Maximum, &cfg).dc, 50);

        // Near-black and pointless-high values clamp to 20-60, named.
        let (cfg, notes) = Config::from_toml("efficient_dimmed_brightness_percent = 0\n").unwrap();
        assert_eq!(cfg.efficient_dimmed_brightness_percent, 20);
        assert_eq!(notes.len(), 1);
        let (cfg, notes) =
            Config::from_toml("efficient_dimmed_brightness_percent = 100\n").unwrap();
        assert_eq!(cfg.efficient_dimmed_brightness_percent, 60);
        assert_eq!(notes.len(), 1);

        // The dim is an absolute level, so it is capped below the
        // normal brightness: a dim above it would brighten the idle
        // screen instead of dimming it, in either mode.
        let cfg = Config {
            efficient_brightness: 30,
            efficient_dimmed_brightness_percent: 60,
            maximum_brightness_battery: 30,
            ..Default::default()
        };
        assert_eq!(get(Mode::Efficient, &cfg).dc, 25);
        assert_eq!(get(Mode::Maximum, &cfg).dc, 25);
        assert!(
            cfg.warnings().iter().any(|w| w.contains("idle dim")),
            "{:?}",
            cfg.warnings()
        );

        // Presets set it (Travel dimmer, Quiet lowest, Present
        // readable) and tweaking it afterwards reads Custom.
        let mut cfg = Config::default();
        SettingsPreset::Travel.apply_to(&mut cfg);
        assert_eq!(cfg.efficient_dimmed_brightness_percent, 25);
        SettingsPreset::Quiet.apply_to(&mut cfg);
        assert_eq!(cfg.efficient_dimmed_brightness_percent, 20);
        SettingsPreset::Present.apply_to(&mut cfg);
        assert_eq!(cfg.efficient_dimmed_brightness_percent, 50);
        cfg.efficient_dimmed_brightness_percent = 45;
        assert_eq!(SettingsPreset::matching(&cfg), None);
    }

    #[test]
    fn brightness_is_per_power_source_and_old_configs_keep_their_pair() {
        // Defaults keep the old pair exactly: Maximum 100/80,
        // Efficient 60/45.
        let cfg = Config::default();
        let pair = |mode: Mode, cfg: &Config| {
            let row = power_settings(mode, cfg)
                .into_iter()
                .find(|x| x.name == "Plan brightness %")
                .unwrap();
            (row.ac, row.dc)
        };
        assert_eq!(pair(Mode::Maximum, &cfg), (100, 80));
        assert_eq!(pair(Mode::Efficient, &cfg), (60, 45));

        // Chosen values apply per source, and the live panel pick
        // follows the source in use; unknown keeps the headline value.
        let (cfg, notes) = Config::from_toml(
            "maximum_brightness = 90\nmaximum_brightness_battery = 70\nefficient_brightness_plugged = 55\nefficient_brightness = 35\n",
        )
        .unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(pair(Mode::Maximum, &cfg), (90, 70));
        assert_eq!(pair(Mode::Efficient, &cfg), (55, 35));
        assert_eq!(live_brightness(Mode::Maximum, &cfg, Some(true)), 90);
        assert_eq!(live_brightness(Mode::Maximum, &cfg, Some(false)), 70);
        assert_eq!(live_brightness(Mode::Efficient, &cfg, Some(true)), 55);
        assert_eq!(live_brightness(Mode::Efficient, &cfg, Some(false)), 35);
        assert_eq!(live_brightness(Mode::Maximum, &cfg, None), 90);
        assert_eq!(live_brightness(Mode::Efficient, &cfg, None), 35);

        // An old config without the new fields derives them exactly as
        // the old table computed them: nothing changes until a slider
        // moves, even with non-default old values.
        let (cfg, notes) =
            Config::from_toml("maximum_brightness = 60\nefficient_brightness = 80\n").unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(pair(Mode::Maximum, &cfg), (60, 60));
        assert_eq!(pair(Mode::Efficient, &cfg), (80, 80));

        // Out-of-range values clamp to the readable 10-100 range, and
        // a battery-brighter-than-plugged-in pair is named a likely
        // mistake, not silently applied.
        let (cfg, notes) = Config::from_toml(
            "maximum_brightness = 50\nmaximum_brightness_battery = 999\nefficient_brightness_plugged = 0\n",
        )
        .unwrap();
        assert_eq!(cfg.maximum_brightness_battery, 100);
        assert_eq!(cfg.efficient_brightness_plugged, 10);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(cfg
            .warnings()
            .iter()
            .any(|w| w.contains("on battery (100%) is higher than plugged in")));
    }

    #[test]
    fn mode_card_lines_non_hybrid_never_claim_p_cores() {
        let eff = mode_card_lines(Mode::Efficient, false, false, Some(60), &Config::default());
        assert!(eff[1].contains("Idle cores park, screen 60 Hz"));
        assert!(!eff.join(" ").contains("P-cores"));
    }

    #[test]
    fn mode_card_lines_desktop_never_claim_battery() {
        // Desktop Efficient is an AC story: boost 1, EPP 50, no battery.
        let desk = mode_card_lines(Mode::Efficient, true, true, Some(120), &Config::default());
        assert!(desk[0].contains("EPP 50 on AC"));
        assert!(!desk.join(" ").to_lowercase().contains("battery"));
        // Unknown panel rates never invent a Hz value.
        let none = mode_card_lines(Mode::Maximum, true, false, None, &Config::default());
        assert!(!none[2].contains("Hz,"));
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
            "NVIDIA GeForce RTX 4070 Ti Laptop GPU".to_string(),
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
        let display_dgpu = vec!["NVIDIA GeForce RTX 4070 Ti Laptop GPU".to_string()];
        assert_eq!(
            gpu_state(ChassisKind::Laptop, &gpus, &display_dgpu, &s),
            GpuState::Active
        );
        // Busiest load alone is not discrete evidence: it may be the
        // integrated GPU while the discrete one sleeps.
        let s = sensors_with(|s| {
            s.gpu_load_percent = Some(30.0);
            s.gpu_display_percent = Some(30.0);
        });
        assert_eq!(
            gpu_state(ChassisKind::Laptop, &gpus, &display, &s),
            GpuState::NotMeasured
        );
        // A load reading in the discrete identity slot is evidence.
        let s = sensors_with(|s| s.gpu_other_percent = Some(30.0));
        assert_eq!(
            gpu_state(ChassisKind::Laptop, &gpus, &display, &s),
            GpuState::Active
        );
        // Mux shape: discrete drives, integrated is the other slot,
        // and the presentation swaps identities instead of lying.
        let s = sensors_with(|s| {
            s.gpu_display_percent = Some(70.0);
            s.gpu_other_percent = Some(5.0);
        });
        assert_eq!(
            gpu_split_presentation(&gpus, &display_dgpu, &s),
            (Some(70.0), Some(5.0), true)
        );
        // Both driving a display: split cannot be named.
        let both = vec![
            "Intel(R) Iris(R) Xe Graphics".to_string(),
            "NVIDIA GeForce RTX 4070 Ti Laptop GPU".to_string(),
        ];
        assert_eq!(
            gpu_split_presentation(&gpus, &both, &s),
            (None, None, false)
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
            "NVIDIA GeForce RTX 4070 Ti Laptop GPU",
            "NVIDIA GeForce RTX 4070 Ti"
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
    fn gpu_load_poll_gate_allows_hybrid_laptop() {
        // PDH GPU Engine counters are passive; a hybrid laptop must poll
        // or its discrete GPU is never counted in game.
        let hybrid = vec![
            "Intel(R) Iris(R) Xe Graphics".to_string(),
            "NVIDIA GeForce RTX 4070 Ti Laptop GPU".to_string(),
        ];
        assert!(gpu_load_poll_allowed(ChassisKind::Laptop, &hybrid, &[]));
        assert!(gpu_load_poll_allowed(
            ChassisKind::Desktop,
            &["AMD Radeon RX 7800 XT".to_string()],
            &[]
        ));
        assert!(!gpu_load_poll_allowed(ChassisKind::Laptop, &[], &[]));
        assert!(!gpu_load_poll_allowed(
            ChassisKind::Desktop,
            &["Microsoft Basic Display Adapter".to_string()],
            &[]
        ));
    }

    #[test]
    fn gpu_loads_split_display_and_discrete() {
        // Display adapter LUID (0, 0x1111) = integrated, other = discrete.
        let instances = vec![
            (
                "pid_1_luid_0x00000000_0x00001111_phys_0_eng_0_engtype_3D".to_string(),
                12.0,
            ),
            (
                "pid_2_luid_0x00000000_0x00001111_phys_0_eng_0_engtype_3D".to_string(),
                8.0,
            ),
            (
                "pid_3_luid_0x00000000_0x00002222_phys_0_eng_0_engtype_3D".to_string(),
                70.0,
            ),
            (
                "pid_3_luid_0x00000000_0x00002222_phys_0_eng_1_engtype_Copy".to_string(),
                5.0,
            ),
        ];
        let (display, discrete, busiest) =
            gpu_loads_from_instances(&instances, Some(&[(0, 0x1111)]));
        assert_eq!(display, Some(20.0));
        assert_eq!(discrete, Some(70.0));
        assert_eq!(busiest, Some(70.0));
        // Discrete asleep: no instances for it, None not fake 0.
        let (display, discrete, _) =
            gpu_loads_from_instances(&instances[..2], Some(&[(0, 0x1111)]));
        assert_eq!(display, Some(20.0));
        assert_eq!(discrete, None);
        assert_eq!(
            gpu_loads_from_instances(&[], Some(&[(0, 0x1111)])),
            (None, None, None)
        );
        // Unknown display set: split unknown, busiest still real.
        assert_eq!(
            gpu_loads_from_instances(&instances, None),
            (None, None, Some(70.0))
        );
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
        assert_eq!(gpu_loads_from_instances(&instances, None).2, Some(80.0));
        assert_eq!(gpu_loads_from_instances(&[], None).2, None);
        assert_eq!(
            gpu_loads_from_instances(&[("x_engtype_3D".to_string(), 250.0)], None).2,
            Some(100.0)
        );
    }

    #[test]
    fn verify_table_short_forms_fit_whole() {
        let rows = verify_rows(&[
            "Lid action: skipped on a desktop (no battery or lid to apply it to)".to_string(),
            "Energy Saver threshold %: skipped on a desktop (no battery or lid to apply it to)"
                .to_string(),
            "P-core max: absent on this system, skipped".to_string(),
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
            manufacturer: "Example Systems".into(),
            model: "Example Desktop Board".into(),
            cpu: "Intel(R) Core(TM) i7-14700".into(),
            gpus: vec!["NVIDIA GeForce RTX 4070".into()],
            display_rates_hz: vec![60, 165],
            chassis_kind: ChassisKind::Desktop,
            ..Default::default()
        };
        let cfg = Config::default();
        for mode in [Mode::Maximum, Mode::Efficient] {
            let rows = mode_plan(&hw, &cfg, mode);
            assert_eq!(rows.len(), 14);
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
            assert!(!get("Battery warning").applied);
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
                "NVIDIA GeForce RTX 4070 Ti Laptop GPU".into(),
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
    fn live_update_speed_choices_are_bounded_and_honest() {
        use std::time::Duration;
        // Default stays the old once-a-second cadence exactly.
        assert_eq!(LiveUpdateSpeed::from_label(""), LiveUpdateSpeed::Normal);
        assert_eq!(
            LiveUpdateSpeed::from_label("something-newer"),
            LiveUpdateSpeed::Normal
        );
        assert_eq!(
            LiveUpdateSpeed::Normal.cadence(),
            Some(Duration::from_millis(1000))
        );
        for speed in LiveUpdateSpeed::ALL {
            assert_eq!(LiveUpdateSpeed::from_label(speed.label()), speed);
            assert!(!speed.summary().is_empty());
        }
        assert_eq!(
            LiveUpdateSpeed::Low.cadence(),
            Some(Duration::from_millis(4000))
        );
        // Paused takes no readings at all; nothing faster than Normal
        // is offered, so the choice can only cost less, never more.
        assert_eq!(LiveUpdateSpeed::Paused.cadence(), None);
        for speed in LiveUpdateSpeed::ALL {
            if let Some(c) = speed.cadence() {
                assert!(c >= Duration::from_millis(1000), "{speed:?}");
            }
        }
        // Freshness window covers two Low intervals so the graph does
        // not flip series between readings; Paused keeps its series.
        assert_eq!(LiveUpdateSpeed::Normal.fresh_window_secs(), 5.0);
        assert_eq!(LiveUpdateSpeed::Low.fresh_window_secs(), 8.0);
        assert!(LiveUpdateSpeed::Paused.fresh_window_secs().is_infinite());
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
        // Cadence: Normal samples once a second, render frames separate.
        assert_eq!(
            LiveUpdateSpeed::Normal.cadence(),
            Some(Duration::from_millis(1000))
        );
        assert_eq!(graph_frame_interval(), Duration::from_millis(100));
        assert_eq!(graph_frame_interval_unfocused(), Duration::from_millis(500));
    }

    #[test]
    fn reduced_motion_snaps_switches_and_steps_the_graph() {
        use std::time::Duration;
        // Only an explicit animations-off answer reduces motion; an
        // unread answer keeps normal motion, never a guess.
        assert!(reduced_motion(Some(false)));
        assert!(!reduced_motion(Some(true)));
        assert!(!reduced_motion(None));
        // Knob snaps to the end under reduced motion, animates and
        // stays inside 0..1 otherwise.
        assert_eq!(switch_position(true, 0.25, true), 1.0);
        assert_eq!(switch_position(false, 0.75, true), 0.0);
        assert_eq!(switch_position(true, 0.25, false), 0.25);
        assert_eq!(switch_position(true, 1.5, false), 1.0);
        // Graph repaints at animation rate normally, only at the
        // reading cadence under reduced motion, focused or not.
        let cadence = Duration::from_millis(1000);
        assert_eq!(
            dashboard_frame_interval(true, false, cadence),
            Duration::from_millis(100)
        );
        assert_eq!(
            dashboard_frame_interval(false, false, cadence),
            Duration::from_millis(500)
        );
        assert_eq!(dashboard_frame_interval(true, true, cadence), cadence);
        assert_eq!(dashboard_frame_interval(false, true, cadence), cadence);
        assert_eq!(animation_time_secs(true), 0.0);
        assert!(animation_time_secs(false) > 0.0);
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
            &[],
            std::slice::from_ref(&entry),
            165,
        );
        assert_eq!(ok.unwrap(), Some(Mode::Maximum));
        // Legacy empty label, no created plan.
        assert_eq!(
            validate_snapshot("", BALANCED_GUID, "", &[], std::slice::from_ref(&entry), 0).unwrap(),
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
            ("Maximum", BALANCED_GUID, "", vec![entry.clone()], 1001),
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
                validate_snapshot(label, prev, created, &[], &entries, hz).is_err(),
                "{label} {prev} {created} {hz}"
            );
        }
    }

    #[test]
    fn snapshot_validation_rejects_crafted_targets() {
        let entry = (
            "HKCU".to_string(),
            r"Software\Microsoft\GameBar".to_string(),
            "AutoGameModeEnabled".to_string(),
            Some(RegVal::Dword(0)),
        );
        // A built-in plan named in the created list is rejected, so
        // rollback can never delete Balanced/High performance/Power saver.
        assert!(validate_snapshot(
            "Maximum",
            "11111111-2222-3333-4444-555555555555",
            "",
            &[BALANCED_GUID.to_string()],
            std::slice::from_ref(&entry),
            60,
        )
        .is_err());
        // A value name this app never wrote, under an allowed key.
        let foreign = (
            "HKLM".to_string(),
            r"SOFTWARE\Policies\Google\Chrome".to_string(),
            "ProxyServer".to_string(),
            Some(RegVal::Str("127.0.0.1:8080".into())),
        );
        assert!(validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "",
            &[],
            std::slice::from_ref(&foreign),
            60,
        )
        .is_err());
        // Right value, wrong hive.
        let wrong_hive = (
            "HKLM".to_string(),
            r"Software\Microsoft\GameBar".to_string(),
            "AutoGameModeEnabled".to_string(),
            Some(RegVal::Dword(0)),
        );
        assert!(validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "",
            &[],
            std::slice::from_ref(&wrong_hive),
            60,
        )
        .is_err());
        // Duplicate target, case-shifted.
        let dup = (
            "HKCU".to_string(),
            r"software\microsoft\gamebar".to_string(),
            "autogamemodeenabled".to_string(),
            None,
        );
        assert!(validate_snapshot("Maximum", BALANCED_GUID, "", &[], &[entry, dup], 60,).is_err());
    }

    #[test]
    fn every_own_registry_write_survives_snapshot_validation() {
        // The backup snapshot captures the old value of every write an
        // apply is about to make, and rollback validates that snapshot
        // against an allowlist before restoring anything. A write whose
        // key is missing from the allowlist therefore makes the app
        // reject its own backup and lose rollback. Cover every variant:
        // both modes, both Edge generations and no Edge, browsers
        // present, and startup flips for useful and junk apps.
        let cfg = Config {
            useful_startup_apps: vec!["ExampleApp".into()],
            junk_startup_apps: vec!["ExampleJunk".into()],
            ..Default::default()
        };
        let mut writes = Vec::new();
        for mode in [Mode::Maximum, Mode::Efficient] {
            for edge_major in [None, Some(120), Some(200)] {
                writes.extend(registry_plan(
                    mode,
                    &cfg,
                    edge_major,
                    BrowserPresence {
                        chrome: true,
                        brave: true,
                    },
                ));
            }
            writes.extend(startup_writes(mode, &cfg, &|_, _, _| true));
        }
        // The MMCSS guardrails are part of the plan and must be covered.
        assert!(writes.iter().any(|w| w.key == MMCSS_KEY));
        // The foreground scheduling guardrail must be covered too.
        assert!(writes.iter().any(|w| w.key == PRIORITY_CONTROL_KEY));
        // One entry per target, as a real snapshot holds: the same
        // value written by several mode/generation variants is
        // captured once.
        let mut entries: Vec<SnapshotEntry> = Vec::new();
        for w in &writes {
            let entry = (
                w.hive.to_string(),
                w.key.clone(),
                w.value.clone(),
                w.val.clone(),
            );
            if !entries.iter().any(|(h, k, v, _)| {
                h.eq_ignore_ascii_case(&entry.0)
                    && k.eq_ignore_ascii_case(&entry.1)
                    && v.eq_ignore_ascii_case(&entry.2)
            }) {
                entries.push(entry);
            }
        }
        validate_snapshot(
            "Maximum",
            BALANCED_GUID,
            "11111111-2222-3333-4444-555555555555",
            &[],
            &entries,
            60,
        )
        .unwrap_or_else(|e| panic!("own writes rejected by snapshot validation: {e}"));
    }

    #[test]
    fn reapply_without_backup_recovers_instead_of_dead_ending() {
        // Identity: GUID wins over name both ways.
        let created = vec!["aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".to_string()];
        assert!(active_is_mode_plan(
            "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "Renamed by user",
            &created,
            true
        ));
        assert!(!active_is_mode_plan(
            "11111111-2222-3333-4444-555555555555",
            "AetherMode Maximum",
            &created,
            true
        ));
        assert!(active_is_mode_plan(
            "11111111-2222-3333-4444-555555555555",
            "AetherMode Maximum",
            &[],
            false
        ));
        assert!(!active_is_mode_plan(
            "11111111-2222-3333-4444-555555555555",
            "Balanced",
            &created,
            true
        ));
        // A mode plan active from another copy in a new folder, AetherMode Maximum
        // active from the previous copy, no usable backup here, Balanced
        // and other plans present. Must recover to Balanced, never abort.
        let schemes = vec![
            (
                "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".to_string(),
                "AetherMode Maximum".to_string(),
            ),
            (BALANCED_GUID.to_string(), "Balanced".to_string()),
            (
                "11111111-2222-3333-4444-555555555555".to_string(),
                "Custom Plan".to_string(),
            ),
        ];
        assert_eq!(
            plan_backup(true, false, &schemes),
            BackupPlan::Recover {
                target_guid: BALANCED_GUID.to_string(),
                target_name: "Balanced".to_string(),
            }
        );
        // Usable original snapshot: preserve it.
        assert_eq!(plan_backup(true, true, &schemes), BackupPlan::Preserve);
        // Non-mode active plan: fresh snapshot of it.
        assert_eq!(plan_backup(false, false, &schemes), BackupPlan::Fresh);
        assert_eq!(plan_backup(false, false, &schemes), BackupPlan::Fresh);
        // No Balanced: recover to any known non-mode plan.
        let no_balanced = vec![
            schemes[0].clone(),
            (
                "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".to_string(),
                "High performance".to_string(),
            ),
        ];
        assert_eq!(
            plan_backup(true, false, &no_balanced),
            BackupPlan::Recover {
                target_guid: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".to_string(),
                target_name: "High performance".to_string(),
            }
        );
        // Only mode plans exist: the one true abort.
        assert!(matches!(
            plan_backup(true, false, &schemes[..1]),
            BackupPlan::Abort { .. }
        ));
    }

    fn dedup_scheme(guid: &str, name: &str) -> (String, String) {
        (guid.to_string(), name.to_string())
    }

    #[test]
    fn dedup_four_mode_plans_keep_exactly_two() {
        // The reported machine: Maximum x2 + Efficient x2, applying
        // Maximum. The fresh plan and the recorded Efficient survive;
        // both duplicates go in the same apply, Balanced and the
        // user's own plan are untouched.
        let schemes = vec![
            dedup_scheme(BALANCED_GUID, "Balanced"),
            dedup_scheme("11111111-1111-1111-1111-111111111111", "AetherMode Maximum"),
            dedup_scheme(
                "22222222-2222-2222-2222-222222222222",
                "AetherMode Efficient",
            ),
            dedup_scheme("33333333-3333-3333-3333-333333333333", "AetherMode Maximum"),
            dedup_scheme(
                "44444444-4444-4444-4444-444444444444",
                "AetherMode Efficient",
            ),
            dedup_scheme("55555555-5555-5555-5555-555555555555", "My Custom Plan"),
            dedup_scheme("66666666-6666-6666-6666-666666666666", "AetherMode Maximum"),
        ];
        let recorded = vec!["22222222-2222-2222-2222-222222222222".to_string()];
        let dedup = plan_dedup(
            &schemes,
            Mode::Maximum,
            "66666666-6666-6666-6666-666666666666",
            Some("66666666-6666-6666-6666-666666666666"),
            &recorded,
            BALANCED_GUID,
        );
        assert_eq!(
            dedup.keep_maximum.as_deref(),
            Some("66666666-6666-6666-6666-666666666666")
        );
        assert_eq!(
            dedup.keep_efficient.as_deref(),
            Some("22222222-2222-2222-2222-222222222222")
        );
        assert_eq!(
            dedup.delete,
            vec![
                "11111111-1111-1111-1111-111111111111".to_string(),
                "33333333-3333-3333-3333-333333333333".to_string(),
                "44444444-4444-4444-4444-444444444444".to_string(),
            ]
        );
        assert!(dedup.protected_mode_named.is_empty());
        assert_eq!(dedup.rollback_target, None);
    }

    #[test]
    fn dedup_keeper_prefers_active_then_recorded_then_first() {
        let schemes = vec![
            dedup_scheme(
                "11111111-1111-1111-1111-111111111111",
                "AetherMode Efficient",
            ),
            dedup_scheme(
                "22222222-2222-2222-2222-222222222222",
                "AetherMode Efficient",
            ),
            dedup_scheme(
                "33333333-3333-3333-3333-333333333333",
                "AetherMode Efficient",
            ),
        ];
        let recorded = vec![
            "11111111-1111-1111-1111-111111111111".to_string(),
            "22222222-2222-2222-2222-222222222222".to_string(),
        ];
        // Active wins over recorded.
        let dedup = plan_dedup(
            &schemes,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("33333333-3333-3333-3333-333333333333"),
            &recorded,
            BALANCED_GUID,
        );
        assert_eq!(
            dedup.keep_efficient.as_deref(),
            Some("33333333-3333-3333-3333-333333333333")
        );
        assert!(!dedup
            .delete
            .iter()
            .any(|g| g == "33333333-3333-3333-3333-333333333333"));
        // No active candidate: the most recently recorded wins.
        let dedup = plan_dedup(
            &schemes,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("99999999-9999-9999-9999-999999999999"),
            &recorded,
            BALANCED_GUID,
        );
        assert_eq!(
            dedup.keep_efficient.as_deref(),
            Some("22222222-2222-2222-2222-222222222222")
        );
        // Nothing recorded: first with the name wins.
        let dedup = plan_dedup(
            &schemes,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("99999999-9999-9999-9999-999999999999"),
            &[],
            BALANCED_GUID,
        );
        assert_eq!(
            dedup.keep_efficient.as_deref(),
            Some("11111111-1111-1111-1111-111111111111")
        );
        assert_eq!(dedup.delete.len(), 2);
    }

    #[test]
    fn dedup_never_deletes_active_builtin_or_other_names() {
        let schemes = vec![
            // Balanced renamed to a mode name: protected, never a keeper.
            dedup_scheme(BALANCED_GUID, "AetherMode Efficient"),
            dedup_scheme("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c", "High performance"),
            dedup_scheme("11111111-1111-1111-1111-111111111111", "AetherMode Maximum"),
            dedup_scheme(
                "22222222-2222-2222-2222-222222222222",
                "AetherMode Maximum 2",
            ),
            dedup_scheme("33333333-3333-3333-3333-333333333333", "aethermode maximum"),
            dedup_scheme("44444444-4444-4444-4444-444444444444", "Gaming"),
        ];
        // The old Maximum is still active (caller switches first):
        // it is never selected for deletion.
        let dedup = plan_dedup(
            &schemes,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("11111111-1111-1111-1111-111111111111"),
            &[],
            "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
        );
        assert!(dedup.delete.is_empty(), "{:?}", dedup.delete);
        assert_eq!(dedup.keep_efficient, None);
        assert_eq!(dedup.protected_mode_named, vec![BALANCED_GUID.to_string()]);
    }

    #[test]
    fn dedup_recorded_renamed_plans_go_rollback_target_stays() {
        let schemes = vec![
            dedup_scheme(BALANCED_GUID, "Balanced"),
            dedup_scheme("11111111-1111-1111-1111-111111111111", "Renamed by user"),
            dedup_scheme("22222222-2222-2222-2222-222222222222", "Also renamed"),
            dedup_scheme(
                "33333333-3333-3333-3333-333333333333",
                "AetherMode Efficient",
            ),
        ];
        let recorded = vec![
            "11111111-1111-1111-1111-111111111111".to_string(),
            "22222222-2222-2222-2222-222222222222".to_string(),
        ];
        let dedup = plan_dedup(
            &schemes,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("99999999-9999-9999-9999-999999999999"),
            &recorded,
            "22222222-2222-2222-2222-222222222222",
        );
        assert_eq!(
            dedup.delete,
            vec!["11111111-1111-1111-1111-111111111111".to_string()]
        );
        assert_eq!(
            dedup.keep_efficient.as_deref(),
            Some("33333333-3333-3333-3333-333333333333")
        );
        assert_eq!(dedup.rollback_target, None);
    }

    #[test]
    fn dedup_rollback_duplicate_retargets_or_is_kept() {
        // Previous plan was a foreign Maximum duplicate: deleting it
        // retargets rollback to Balanced instead of stranding it.
        let schemes = vec![
            dedup_scheme(BALANCED_GUID, "Balanced"),
            dedup_scheme("11111111-1111-1111-1111-111111111111", "AetherMode Maximum"),
            dedup_scheme(
                "22222222-2222-2222-2222-222222222222",
                "AetherMode Efficient",
            ),
            dedup_scheme("99999999-9999-9999-9999-999999999999", "AetherMode Maximum"),
        ];
        let dedup = plan_dedup(
            &schemes,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("99999999-9999-9999-9999-999999999999"),
            &[],
            "11111111-1111-1111-1111-111111111111",
        );
        assert_eq!(
            dedup.delete,
            vec!["11111111-1111-1111-1111-111111111111".to_string()]
        );
        assert_eq!(
            dedup.rollback_target,
            Some((BALANCED_GUID.to_string(), "Balanced".to_string()))
        );
        // No Balanced and no non-mode plan: the kept Efficient is the
        // target. With no other mode either, the duplicate is kept
        // rather than stranding rollback.
        let no_balanced = &schemes[1..];
        let dedup = plan_dedup(
            no_balanced,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("99999999-9999-9999-9999-999999999999"),
            &[],
            "11111111-1111-1111-1111-111111111111",
        );
        assert_eq!(
            dedup.rollback_target,
            Some((
                "22222222-2222-2222-2222-222222222222".to_string(),
                "AetherMode Efficient".to_string()
            ))
        );
        let only_maximum = vec![schemes[1].clone(), schemes[3].clone()];
        let dedup = plan_dedup(
            &only_maximum,
            Mode::Maximum,
            "99999999-9999-9999-9999-999999999999",
            Some("99999999-9999-9999-9999-999999999999"),
            &[],
            "11111111-1111-1111-1111-111111111111",
        );
        assert!(dedup.delete.is_empty(), "{:?}", dedup.delete);
        assert_eq!(dedup.rollback_target, None);
        assert_eq!(dedup.keep_efficient, None);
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
        assert_eq!(gpu_loads_from_instances(&instances, None).2, Some(90.0));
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
        let text = diagnostic(&hw, &cfg, Some(&report), None, &[], "2026-01-01 00:00");
        assert!(text.contains("## Problems found"));
        assert!(text.contains("[ERROR] Display refresh"));
    }

    #[test]
    fn battery_runtime_estimate_is_bounded_and_labelled() {
        // 80% of 50 Wh = 40 Wh at 10 W = 4 h exactly.
        assert_eq!(
            battery_runtime_minutes(Some(80), Some(50_000), Some(10.0)),
            Some(240)
        );
        assert_eq!(
            battery_runtime_label(240),
            "about 4 h left at current drain"
        );
        assert_eq!(
            battery_runtime_label(200),
            "about 3 h 20 min left at current drain"
        );
        assert_eq!(battery_runtime_short_label(200), "~3 h 20 min left");
        assert_eq!(
            battery_runtime_label(45),
            "about 45 min left at current drain"
        );
        // Missing or implausible inputs stay unknown, never invented.
        for args in [
            (None, Some(50_000), Some(10.0)),
            (Some(0), Some(50_000), Some(10.0)),
            (Some(101), Some(50_000), Some(10.0)),
            (Some(80), None, Some(10.0)),
            (Some(80), Some(0), Some(10.0)),
            (Some(80), Some(999_000), Some(10.0)),
            (Some(80), Some(50_000), None),
            (Some(80), Some(50_000), Some(0.0)),
            (Some(80), Some(50_000), Some(f32::NAN)),
            // Near-zero drain would claim days: not shown.
            (Some(100), Some(100_000), Some(0.5)),
        ] {
            assert_eq!(battery_runtime_minutes(args.0, args.1, args.2), None);
        }
        // Summary line carries the estimate only on battery.
        let mut hw = Hardware {
            has_battery: true,
            battery_percent: Some(80),
            battery_full_mwh: Some(50_000),
            discharge_watts: Some(10.0),
            on_ac: Some(false),
            ..Default::default()
        };
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l.contains("about 4 h left at current drain")));
        hw.on_ac = Some(true);
        assert!(hw
            .summary_lines()
            .iter()
            .all(|l| !l.contains("left at current drain")));
    }

    #[test]
    fn battery_charge_estimate_is_bounded_and_labelled() {
        // 50 Wh pack at 60%, charging at 20 W: 20 Wh missing = 60 min.
        assert_eq!(
            battery_charge_minutes(Some(60), Some(50_000), Some(20.0)),
            Some(60)
        );
        assert_eq!(
            battery_charge_label(80),
            "about 1 h 20 min to full at current charge rate"
        );
        assert_eq!(battery_charge_short_label(80), "~1 h 20 min to full");
        assert_eq!(
            battery_charge_label(35),
            "about 35 min to full at current charge rate"
        );
        // Full, missing or implausible inputs stay unknown.
        for args in [
            (None, Some(50_000), Some(20.0)),
            (Some(100), Some(50_000), Some(20.0)),
            (Some(101), Some(50_000), Some(20.0)),
            (Some(60), None, Some(20.0)),
            (Some(60), Some(0), Some(20.0)),
            (Some(60), Some(999_000), Some(20.0)),
            (Some(60), Some(50_000), None),
            (Some(60), Some(50_000), Some(0.0)),
            (Some(60), Some(50_000), Some(f32::NAN)),
            // Trickle rate on a near-empty large pack would claim
            // days: not shown.
            (Some(0), Some(100_000), Some(0.5)),
        ] {
            assert_eq!(battery_charge_minutes(args.0, args.1, args.2), None);
        }
        // Summary line carries the estimate only plugged in.
        let mut hw = Hardware {
            has_battery: true,
            battery_percent: Some(60),
            battery_full_mwh: Some(50_000),
            charge_watts: Some(20.0),
            on_ac: Some(true),
            ..Default::default()
        };
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l.contains("charging about 20.0 W")
                && l.contains("about 1 h to full at current charge rate")));
        hw.on_ac = Some(false);
        assert!(hw
            .summary_lines()
            .iter()
            .all(|l| !l.contains("to full at current charge rate")));
    }

    #[test]
    fn diagnose_tiers_worn_battery_health_only_on_portables() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            battery_design_mwh: Some(50000),
            battery_cycles: Some(900),
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread or healthy: never flagged.
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        hw.battery_health = Some(80);
        hw.battery_full_mwh = Some(40000);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        // 60-79: info only.
        hw.battery_health = Some(79);
        hw.battery_full_mwh = Some(39500);
        let p = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].area, "Battery health");
        assert_eq!(p[0].severity, Severity::Info);
        // 40-59 and below 40: warn, with capacity evidence and the
        // physical swelling check capacity numbers cannot make.
        for (h, full) in [(59, 29500), (39, 19500)] {
            hw.battery_health = Some(h);
            hw.battery_full_mwh = Some(full);
            let p = diagnose(&hw, &cfg, None, None, &[]);
            assert_eq!(p.len(), 1);
            assert_eq!(p[0].severity, Severity::Warn);
            assert!(p[0].evidence.contains(&format!("{full} mWh of 50000 mWh")));
            assert!(p[0].evidence.contains("900 cycles"));
            assert!(p[0].fix.contains("bulges or lifts"));
            assert!(p[0].fix.contains("cannot detect swelling"));
        }
        // Desktop UPS reading: never flagged.
        hw.chassis_kind = ChassisKind::Desktop;
        assert!(diagnose(&hw, &cfg, None, None, &[])
            .iter()
            .all(|p| p.area != "Battery health"));
    }

    #[test]
    fn battery_temperature_conversion_and_tiers() {
        // Driver tenths of Kelvin: 3047 = 31.5 C; placeholders and
        // absurd answers stay unknown.
        assert_eq!(battery_temperature_tenths_c(3047), Some(315));
        assert_eq!(battery_temperature_tenths_c(2732), Some(0));
        assert_eq!(battery_temperature_tenths_c(0), None);
        assert_eq!(battery_temperature_tenths_c(4000), None);
        assert_eq!(battery_temperature_label(315), "31.5 \u{00b0}C");
        assert_eq!(battery_temperature_label(-20), "-2.0 \u{00b0}C");

        let cfg = Config::default();
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            on_ac: Some(false),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        // Unread and ordinary warmth: never flagged.
        for t in [None, Some(449), Some(0)] {
            hw.battery_temperature_tenths_c = t;
            assert!(diagnose(&hw, &cfg, None, None, &[])
                .iter()
                .all(|p| p.area != "Battery temperature"));
        }
        // 45.0 info, 50.0 warn, below freezing info.
        for (t, severity) in [
            (450, Severity::Info),
            (500, Severity::Warn),
            (-1, Severity::Info),
        ] {
            hw.battery_temperature_tenths_c = Some(t);
            let p = diagnose(&hw, &cfg, None, None, &[]);
            let found: Vec<_> = p
                .iter()
                .filter(|p| p.area == "Battery temperature")
                .collect();
            assert_eq!(found.len(), 1, "t={t}");
            assert_eq!(found[0].severity, severity, "t={t}");
            assert!(found[0].evidence.contains("model-specific"), "t={t}");
        }
        // Desktop UPS reading: never flagged.
        hw.chassis_kind = ChassisKind::Desktop;
        hw.battery_temperature_tenths_c = Some(550);
        assert!(diagnose(&hw, &cfg, None, None, &[])
            .iter()
            .all(|p| p.area != "Battery temperature"));
    }

    #[test]
    fn diagnose_names_charge_care_only_full_on_ac_portable() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(94),
            on_ac: Some(true),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Below the high-charge point, on battery, or unread AC
        // state: no advice, a snapshot proves none of it.
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        hw.battery_percent = Some(100);
        hw.on_ac = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        hw.on_ac = None;
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        // Full on AC: info only, conditional wording, maker control.
        hw.on_ac = Some(true);
        let p = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].area, "Battery care");
        assert_eq!(p[0].severity, Severity::Info);
        assert!(p[0].finding.contains("If this machine lives plugged in"));
        assert!(p[0].evidence.contains("cannot show how long"));
        assert!(p[0].fix.contains("about 80%"));
        assert!(p[0].fix.contains("below 50%"));
        assert!(p[0].fix.contains("never sets a charge limit"));
        // Desktop UPS at full charge: never flagged.
        hw.chassis_kind = ChassisKind::Desktop;
        assert!(diagnose(&hw, &cfg, None, None, &[])
            .iter()
            .all(|p| p.area != "Battery care"));
    }

    #[test]
    fn diagnose_tiers_low_free_space_by_update_need() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            storage_capacity_gb: Some(512),
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread, and at or above the feature-update top end: never
        // flagged, and the summary says unknown instead of guessing.
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l.contains("free space unknown")));
        hw.storage_free_bytes = Some(11_000_000_000);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l.contains("11.0 GB free")));
        // 6-11 GB: info only. 3-6 and under 3: warn, with the
        // manual-review fix and no deletion by this app.
        for (free, severity, needle) in [
            (8_500_000_000u64, Severity::Info, "may still ask for more"),
            (5_999_999_999, Severity::Warn, "cannot start"),
            (2_990_000_000, Severity::Warn, "may not install"),
        ] {
            hw.storage_free_bytes = Some(free);
            let p = diagnose(&hw, &cfg, None, None, &[]);
            assert_eq!(p.len(), 1, "{free}");
            assert_eq!(p[0].area, "Storage space");
            assert_eq!(p[0].severity, severity, "{free}");
            assert!(p[0].finding.contains(needle), "{}", p[0].finding);
            assert!(p[0].evidence.contains("512 GB system volume"));
            assert!(p[0].fix.contains("Cleanup recommendations"));
            assert!(p[0].fix.contains("never deletes files"));
        }
        // Labels truncate below 20 GB: just under a threshold never
        // reads as at or above it.
        assert_eq!(storage_free_label(2_990_000_000), "2.9 GB");
        assert_eq!(storage_free_label(420_000_000_000), "420 GB");
        assert_eq!(storage_free_label(0), "0.0 GB");
    }

    #[test]
    fn diagnose_tiers_pending_restart_markers() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread markers, then read-and-none: never flagged, and
        // the summary tells unknown apart from none found.
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Restart pending: unknown"));
        hw.restart_pending_reasons = Some(vec![]);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Restart pending: no restart markers found"));
        // File renames alone: info only, manual restart, markers
        // never deleted by hand or by this app.
        hw.restart_pending_reasons = Some(vec!["pending-file-rename".into()]);
        let p = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].area, "Restart pending");
        assert_eq!(p[0].severity, Severity::Info);
        assert!(p[0].evidence.contains("pending file rename operations"));
        assert!(p[0].fix.contains("choose Restart (not Shut Down"));
        assert!(p[0].fix.contains("never restarts Windows"));
        assert!(p[0].fix.contains("do not delete them by hand"));
        // Windows Update or servicing markers warn, even beside a
        // file-rename marker, and every marker is named.
        for code in ["windows-update", "component-servicing"] {
            hw.restart_pending_reasons = Some(vec![code.into(), "pending-file-rename".into()]);
            let p = diagnose(&hw, &cfg, None, None, &[]);
            assert_eq!(p.len(), 1, "{code}");
            assert_eq!(p[0].severity, Severity::Warn, "{code}");
            assert!(p[0].finding.contains("half finished"), "{code}");
            assert!(p[0].fix.contains("Applying now is not blocked"), "{code}");
        }
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Restart pending: yes (Windows component servicing, pending file rename operations)"
        }));
    }

    #[test]
    fn uptime_label_is_plain_and_long_uptime_is_never_flagged() {
        assert_eq!(uptime_label(0), "under 1 min");
        assert_eq!(uptime_label(59), "under 1 min");
        assert_eq!(uptime_label(42 * 60), "42 min");
        assert_eq!(uptime_label(3 * 3600 + 12 * 60), "3 h 12 min");
        assert_eq!(
            uptime_label(2 * 86_400 + 4 * 3600 + 9 * 60),
            "2 d 4 h 9 min"
        );
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread: unknown, never flagged.
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Windows uptime: unknown"));
        // Weeks up with Fast Startup on: named with both caveats,
        // still not a problem on its own.
        hw.uptime_seconds = Some(21 * 86_400);
        hw.fast_startup_enabled = Some(true);
        hw.hibernate_enabled = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Windows uptime: 21 d 0 h 0 min since Windows started (includes sleep and hibernation, not awake time; with Fast Startup on, Shut Down does not reset it, Restart does)"
        }));
        // Fast Startup off: no shutdown caveat claimed.
        hw.fast_startup_enabled = Some(false);
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Windows uptime: 21 d 0 h 0 min since Windows started (includes sleep and hibernation, not awake time)"
        }));
    }

    #[test]
    fn diagnose_flags_only_explicitly_disabled_hibernate() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent or unreadable: unknown, never a proven problem.
        assert_eq!(hw.hibernate_enabled, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| l == "Hibernate: unknown"));
        hw.hibernate_enabled = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        // Explicitly disabled: hybrid sleep, the hibernate timer and
        // the critical-battery hibernate all rely on it.
        hw.hibernate_enabled = Some(false);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        let p = problems.iter().find(|p| p.area == "Hibernate").unwrap();
        assert_eq!(p.severity, Severity::Warn);
        assert!(p.evidence.contains("HibernateEnabled is 0"));
        assert!(p.fix.contains("powercfg /hibernate on"));
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Hibernate: disabled in Windows"));
        // Reduced hiberfile: Fast Startup only, so the same protections
        // cannot work even though hibernate looks enabled; a full file
        // and an unknown type are never flagged, and the disabled
        // warning above is not doubled.
        hw.hibernate_enabled = Some(true);
        hw.hiberfile_reduced = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        let p = problems.iter().find(|p| p.area == "Hibernate").unwrap();
        assert_eq!(p.severity, Severity::Warn);
        assert!(p.evidence.contains("HiberFileType is 1"));
        assert!(p.fix.contains("powercfg /hibernate /type full"));
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Hibernate: reduced file (Fast Startup only)"));
        hw.hiberfile_reduced = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Hibernate: enabled (full file)"));
        hw.hiberfile_reduced = None;
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        hw.hibernate_enabled = Some(false);
        hw.hiberfile_reduced = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.iter().filter(|p| p.area == "Hibernate").count(), 1);
        // Fast Startup: neither state is a problem, so it is only
        // reported; with hibernate disabled it cannot work whatever
        // the toggle says, and unknown stays unknown.
        hw.hibernate_enabled = Some(true);
        hw.hiberfile_reduced = Some(false);
        assert_eq!(hw.fast_startup_enabled, None);
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Fast Startup: unknown"));
        hw.fast_startup_enabled = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Fast Startup: on (Shut Down hibernates the kernel; Restart is the full cycle)"
        }));
        hw.fast_startup_enabled = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Fast Startup: off (Shut Down is a full power-off)"));
        hw.hibernate_enabled = Some(false);
        hw.fast_startup_enabled = Some(true);
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Fast Startup: unavailable (hibernate disabled)"));
    }

    #[test]
    fn diagnose_flags_only_explicitly_disabled_power_throttling() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Intel(R) Iris(R) Xe Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent or unreadable: unknown, never a proven problem.
        assert_eq!(hw.power_throttling_off, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Power throttling: unknown"));
        // Explicit 0: not forced off, never flagged.
        hw.power_throttling_off = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Power throttling: not forced off"));
        // Explicit 1: background work is not held to efficient
        // modes, so Efficient on battery saves less than it looks.
        hw.power_throttling_off = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        let p = problems
            .iter()
            .find(|p| p.area == "Power throttling")
            .unwrap();
        assert_eq!(p.severity, Severity::Warn);
        assert!(p.evidence.contains("PowerThrottlingOff is 1"));
        assert!(p.fix.contains("Not Configured"));
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Power throttling: disabled system-wide (background work is not held to efficient modes)"
        }));
    }

    #[test]
    fn gpu_scheduling_state_is_shown_and_never_flagged() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent: Windows/driver default, shown unknown, never flagged.
        assert_eq!(hw.gpu_scheduling, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "GPU scheduling: unknown (no explicit setting; Windows/driver default)"
        }));
        // Explicit off and on are both legitimate: results vary by
        // GPU and driver, so neither is a problem.
        hw.gpu_scheduling = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "GPU scheduling: off (CPU schedules GPU work)"));
        hw.gpu_scheduling = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "GPU scheduling: on (supported GPU schedules its own work; a change needs a restart)"
        }));
        // The app never writes HwSchMode in either mode.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes.iter().any(|x| x.value == "HwSchMode"));
        }
    }

    #[test]
    fn memory_integrity_state_is_shown_and_never_flagged() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent: Windows may still enable it by default on eligible
        // machines, so it stays unknown and is never flagged.
        assert_eq!(hw.memory_integrity, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Memory integrity: unknown (no explicit setting; Windows may still enable it by default)"
        }));
        // Configured off and on are both shown, never diagnosed: it
        // is a security protection, and turning it off for speed is
        // never suggested.
        hw.memory_integrity = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Memory integrity: configured off (kernel code checks run in the normal kernel)"
        }));
        hw.memory_integrity = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Memory integrity: configured on (kernel code checks run in the hypervisor; a change needs a restart)"
        }));
        // The app never writes the DeviceGuard value in either mode.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes
                .iter()
                .any(|x| x.key.contains("HypervisorEnforcedCodeIntegrity")));
        }
    }

    #[test]
    fn secure_boot_off_warns_and_unknown_never_flags() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent: legacy boot or unsupported firmware cannot be
        // told from off, so it stays unknown and is never flagged.
        assert_eq!(hw.secure_boot, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Secure Boot: unknown"));
        // Reported on: shown, never flagged.
        hw.secure_boot = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Secure Boot: on as Windows reports it (startup software is checked against trusted signatures)"
        }));
        // Reported off: one warning, manual firmware steps only,
        // recovery key named before any change, and editing the
        // reporting value is never presented as a fix.
        hw.secure_boot = Some(false);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warn);
        assert_eq!(problems[0].area, "Secure Boot");
        assert!(problems[0].evidence.contains("UEFISecureBootEnabled is 0"));
        assert!(problems[0].fix.contains("recovery key"));
        assert!(problems[0].fix.contains("ignore this"));
        assert!(problems[0].fix.contains("never changes firmware"));
        assert!(problems[0].fix.contains("do not edit the registry value"));
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Secure Boot: off as Windows reports it (startup software is not checked against trusted signatures)"
        }));
        // The app never writes the Secure Boot value in either mode.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes.iter().any(|x| x.value == "UEFISecureBootEnabled"));
            assert!(!writes.iter().any(|x| x.key.contains("SecureBoot")));
        }
    }

    #[test]
    fn uac_off_and_never_notify_warn_and_unknown_never_flags() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent: unknown, never flagged, default not claimed,
        // even with a Never notify prompt value beside it.
        assert_eq!(hw.uac_enabled, None);
        hw.uac_never_notify = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "User Account Control: unknown"));
        // On with a prompting behaviour: shown, never flagged.
        hw.uac_enabled = Some(true);
        hw.uac_never_notify = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "User Account Control: on (administrator approval mode is enabled, so apps must ask before administrator changes)"
        }));
        // On but Never notify: one warning, manual slider steps,
        // intentional case named, no restart claimed.
        hw.uac_never_notify = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warn);
        assert_eq!(problems[0].area, "User Account Control");
        assert!(problems[0]
            .evidence
            .contains("ConsentPromptBehaviorAdmin is 0"));
        assert!(problems[0].fix.contains("ignore this"));
        assert!(problems[0].fix.contains("no restart is needed"));
        assert!(problems[0].fix.contains("never changes security settings"));
        assert!(hw.summary_lines().iter().any(|l| {
            l == "User Account Control: on but set to Never notify (administrator elevation is approved without a prompt)"
        }));
        // Off entirely: one warning whichever prompt value sits
        // beside it, restart named, policy path named.
        hw.uac_enabled = Some(false);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warn);
        assert!(problems[0].evidence.contains("EnableLUA is 0"));
        assert!(problems[0].fix.contains("ignore this"));
        assert!(problems[0].fix.contains("restart Windows"));
        assert!(problems[0].fix.contains("Admin Approval Mode"));
        assert!(problems[0].fix.contains("never changes security settings"));
        assert!(hw.summary_lines().iter().any(|l| {
            l == "User Account Control: off (administrators run with full rights and apps are not asked before system changes; turning it back on needs a restart)"
        }));
        // The app never writes either UAC value in either mode.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes.iter().any(|x| x.value == "EnableLUA"));
            assert!(!writes
                .iter()
                .any(|x| x.value == "ConsentPromptBehaviorAdmin"));
            assert!(!writes.iter().any(|x| x.key.ends_with(r"Policies\System")));
        }
    }

    #[test]
    fn remote_desktop_allowed_warns_and_unknown_never_flags() {
        assert_eq!(resolve_remote_desktop(Some(0), Some(1), true), Some(false));
        assert_eq!(resolve_remote_desktop(Some(1), Some(0), true), Some(false));
        assert_eq!(resolve_remote_desktop(Some(0), None, true), Some(true));
        assert_eq!(resolve_remote_desktop(Some(0), Some(0), true), Some(true));
        assert_eq!(resolve_remote_desktop(Some(0), None, false), None);
        assert_eq!(resolve_remote_desktop(None, None, true), None);
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        assert_eq!(hw.remote_desktop_allowed, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Remote Desktop incoming: unknown"));
        hw.remote_desktop_allowed = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Remote Desktop incoming: not allowed"));
        hw.remote_desktop_allowed = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warn);
        assert_eq!(problems[0].area, "Remote Desktop");
        assert!(problems[0].evidence.contains("fDenyTSConnections is 0"));
        assert!(problems[0].fix.contains("ignore this"));
        assert!(problems[0]
            .fix
            .contains("Settings > System > Remote Desktop"));
        assert!(problems[0]
            .fix
            .contains("never changes Remote Desktop or security settings"));
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes.iter().any(|x| x.value == "fDenyTSConnections"));
            assert!(!writes.iter().any(|x| x.key.contains("Terminal Server")));
            assert!(!writes.iter().any(|x| x.key.contains("Terminal Services")));
        }
    }

    #[test]
    fn firewall_profile_off_warns_and_unknown_never_flags() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread: unknown, never flagged, default not claimed.
        assert_eq!(hw.firewall_off_profiles, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Windows firewall: unknown"));
        // Every profile read and on: shown, never flagged.
        hw.firewall_off_profiles = Some(vec![]);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| { l == "Windows firewall: on for the domain, private and public profiles" }));
        // Private and public explicitly off: one warning naming
        // both profiles and their registry nodes, the managed
        // cases first, manual Windows Security steps only.
        hw.firewall_off_profiles = Some(vec!["private".into(), "public".into()]);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warn);
        assert_eq!(problems[0].area, "Windows firewall");
        assert!(problems[0].finding.contains("private, public profiles"));
        assert!(problems[0].evidence.contains("EnableFirewall is 0"));
        assert!(problems[0].evidence.contains("StandardProfile"));
        assert!(problems[0].evidence.contains("PublicProfile"));
        assert!(problems[0].fix.contains("another firewall provider"));
        assert!(problems[0].fix.contains("ignore this"));
        assert!(problems[0]
            .fix
            .contains("Windows Security > Firewall & network protection"));
        assert!(problems[0].fix.contains("allow that app"));
        assert!(problems[0].fix.contains("never changes firewall"));
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Windows firewall: off for the private, public profiles (unsolicited network connections on that kind of network are not filtered by Windows)"
        }));
        // An unknown profile code stays named as unknown instead
        // of being dropped or guessed at.
        hw.firewall_off_profiles = Some(vec!["future".into()]);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].finding.contains("an unknown profile profile"));
        // The app never writes a firewall value in either mode.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes.iter().any(|x| x.value == "EnableFirewall"));
            assert!(!writes.iter().any(|x| x.key.contains("FirewallPolicy")));
        }
    }

    #[test]
    fn automatic_updates_disabled_warns_and_unknown_never_flags() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent: unknown, never flagged, enabled not claimed.
        assert_eq!(hw.automatic_updates_disabled, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Automatic Windows updates: unknown (no explicit policy value read)"
        }));
        // Explicit enabled: shown with its limit, never flagged.
        hw.automatic_updates_disabled = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| { l.starts_with("Automatic Windows updates: enabled by policy") }));
        // Explicit disabled: one warning naming the value, the
        // managed cases first, manual policy steps only.
        hw.automatic_updates_disabled = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warn);
        assert_eq!(problems[0].area, "Windows updates");
        assert!(problems[0].finding.contains("disabled by policy"));
        assert!(problems[0].evidence.contains("NoAutoUpdate is 1"));
        assert!(problems[0].evidence.contains("WindowsUpdate"));
        assert!(problems[0].fix.contains("another servicing route"));
        assert!(problems[0].fix.contains("ignore this"));
        assert!(problems[0]
            .fix
            .contains("Configure Automatic Updates to Not Configured"));
        assert!(problems[0].fix.contains("Settings > Windows Update"));
        assert!(problems[0].fix.contains("never changes update"));
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| { l.starts_with("Automatic Windows updates: disabled by policy") }));
        // The app never writes the update policy in either mode.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes.iter().any(|x| x.value == "NoAutoUpdate"));
            assert!(!writes.iter().any(|x| x.key.contains("WindowsUpdate")));
        }
    }

    #[test]
    fn trim_off_warns_only_on_confirmed_ssd_and_unknown_never_flags() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            storage: StorageKind::Nvme,
            ..Default::default()
        };
        let cfg = Config::default();
        // Absent: unknown, never flagged, default not claimed.
        assert_eq!(hw.delete_notify_policy_disabled, None);
        assert_eq!(hw.ntfs_delete_notify_disabled, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "SSD TRIM (delete notifications): unknown (no explicit Windows setting read)"
        }));
        // One switch on, the other unread: not claimed on.
        hw.ntfs_delete_notify_disabled = Some(false);
        assert!(hw.summary_lines().iter().any(|l| {
            l.starts_with("SSD TRIM (delete notifications): unknown (only one of the two Windows switches could be read)")
        }));
        // Both explicit on: shown with its limit, never flagged.
        hw.delete_notify_policy_disabled = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "SSD TRIM (delete notifications): on in Windows (Windows sends them; whether the drive and controller pass them on is not proven by this)"
        }));
        hw.delete_notify_policy_disabled = None;
        // Explicit NTFS off on an NVMe SSD: one warning, manual
        // fsutil steps, intentional-off ignore path named.
        hw.ntfs_delete_notify_disabled = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warn);
        assert_eq!(problems[0].area, "Storage TRIM");
        assert!(problems[0]
            .evidence
            .contains("NtfsDisableDeleteNotify is 1"));
        assert!(problems[0].fix.contains("ignore this"));
        assert!(problems[0]
            .fix
            .contains("fsutil behavior set DisableDeleteNotify 0"));
        assert!(problems[0].fix.contains("never runs fsutil"));
        assert!(hw.summary_lines().iter().any(|l| {
            l == "SSD TRIM (delete notifications): off for NTFS in Windows (an SSD is not told which blocks deletes freed)"
        }));
        // Same value on a hard disk or unread drive kind is not
        // called a problem: TRIM does not apply the same way.
        hw.storage = StorageKind::Hdd;
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        hw.storage = StorageKind::Unknown;
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        // Policy off on a SATA SSD warns too, naming the policy.
        hw.storage = StorageKind::Sata;
        hw.ntfs_delete_notify_disabled = None;
        hw.delete_notify_policy_disabled = Some(true);
        let problems = diagnose(&hw, &cfg, None, None, &[]);
        assert_eq!(problems.len(), 1);
        assert!(problems[0]
            .evidence
            .contains("DisableDeleteNotification is 1"));
        assert!(problems[0].fix.contains("Not Configured"));
        // The app never writes either value in either mode.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(!writes
                .iter()
                .any(|x| x.value == "DisableDeleteNotification"));
            assert!(!writes.iter().any(|x| x.value == "NtfsDisableDeleteNotify"));
        }
    }

    #[test]
    fn energy_saver_now_is_shown_and_never_flagged() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread: unknown, never flagged.
        assert_eq!(hw.energy_saver_on, None);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Battery/Energy Saver now: unknown"));
        // Off and on are both shown plainly; on explains the
        // dimmer screen instead of being called a problem,
        // because saver on by hand or by level is a choice.
        hw.energy_saver_on = Some(false);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Battery/Energy Saver now: off"));
        hw.energy_saver_on = Some(true);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Battery/Energy Saver now: on (Windows is saving energy now: expect a dimmer screen and held-back background work until it turns off)"
        }));
        // A desktop with no battery says not applicable, even
        // when the flag itself could not be read.
        hw.chassis_kind = ChassisKind::Desktop;
        hw.has_battery = false;
        hw.energy_saver_on = None;
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Battery/Energy Saver now: not applicable (no battery)"));
    }

    #[test]
    fn display_count_is_shown_and_never_flagged() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread and zero both read unknown: zero visible
        // displays is not a real desktop, so it is never claimed.
        assert_eq!(hw.display_count, None);
        assert_eq!(display_count_label(None, true), "unknown");
        assert_eq!(display_count_label(Some(0), true), "unknown");
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Displays in use: unknown"));
        // One display is plain, with no battery clause.
        hw.display_count = Some(1);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Displays in use: 1 visible display"));
        // An extra display on a battery machine names the
        // possible graphics cost as a can, not a does, because
        // port wiring decides it; it is context, never a problem.
        hw.display_count = Some(2);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Displays in use: 2 visible displays (an extra display can keep a graphics processor awake, depending on how its port is wired, so battery use can stay higher even for light work)"
        }));
        // Without a battery there is no battery clause.
        hw.has_battery = false;
        hw.chassis_kind = ChassisKind::Desktop;
        assert_eq!(display_count_label(Some(3), false), "3 visible displays");
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Displays in use: 2 visible displays"));
    }

    #[test]
    fn memory_commit_is_shown_and_never_flagged() {
        let mut hw = Hardware {
            manufacturer: "Example".into(),
            model: "Laptop 1".into(),
            cpu: "Example CPU".into(),
            logical_processors: 8,
            gpus: vec!["Example Graphics".into()],
            ram_total_gb: 16,
            ram_sticks: 2,
            display_rates_hz: vec![60],
            elevated: true,
            chassis_kind: ChassisKind::Laptop,
            has_battery: true,
            battery_percent: Some(80),
            vendor_software: vec!["Example Center".into()],
            ..Default::default()
        };
        let cfg = Config::default();
        // Unread, half-read and a zero limit all read unknown:
        // a commit figure is never invented from RAM alone.
        assert_eq!(memory_commit_label(None, None, None), "unknown");
        assert_eq!(memory_commit_label(Some(1), None, None), "unknown");
        assert_eq!(memory_commit_label(None, Some(2), None), "unknown");
        assert_eq!(memory_commit_label(Some(1), Some(0), None), "unknown");
        assert!(hw
            .summary_lines()
            .iter()
            .any(|l| l == "Memory commit: unknown"));
        // Measured values name the share and the peak since
        // Windows started, with the soft-limit caveat; even a
        // peak above today's limit is context, never a problem
        // on one snapshot, because the limit can grow.
        let gib = 1_073_741_824u64;
        hw.commit_used_bytes = Some(24 * gib);
        hw.commit_limit_bytes = Some(48 * gib);
        hw.commit_peak_bytes = Some(52 * gib);
        assert!(diagnose(&hw, &cfg, None, None, &[]).is_empty());
        assert!(hw.summary_lines().iter().any(|l| {
            l == "Memory commit: 24.0 GB of 48.0 GB limit now (50%), peak 52.0 GB since Windows started, backed by RAM plus paging files; the limit can grow when Windows manages the paging file, and programs can fail to get memory as commit nears it even while RAM looks free"
        }));
        // No peak read, no peak clause.
        hw.commit_peak_bytes = None;
        assert!(
            memory_commit_label(hw.commit_used_bytes, hw.commit_limit_bytes, None)
                .starts_with("24.0 GB of 48.0 GB limit now (50%), backed by")
        );
        // Neither mode writes paging-file settings.
        for mode in [Mode::Maximum, Mode::Efficient] {
            let writes = registry_plan(mode, &cfg, Some(120), BrowserPresence::default());
            assert!(writes.iter().all(|w| {
                !w.key.to_ascii_lowercase().contains("paging")
                    && !w.value.to_ascii_lowercase().contains("paging")
            }));
        }
    }

    #[test]
    fn diagnose_never_flags_success_lines_mentioning_failure() {
        // Regression: Maximum
        // applied and verified 26/26 with 0 failed steps, the session
        // log card read "5 warnings - 0 errors", yet Problems found
        // showed an ERROR whose evidence was the [OK] registry line,
        // because diagnosis keyword-matched "failed" in plain text.
        // Exact lines from that report, with their true severities:
        let hw = Hardware {
            manufacturer: "Example Board Co.".into(),
            model: "Example Desktop Board".into(),
            cpu: "13th Gen Intel(R) Core(TM) i7-13700".into(),
            logical_processors: 16,
            gpus: vec!["NVIDIA GeForce RTX 4070".into()],
            ram_total_gb: 32,
            ram_sticks: 2,
            display_rates_hz: vec![165],
            elevated: true,
            chassis_kind: ChassisKind::Desktop,
            vendor_software: vec!["Example Control Center".into()],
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
        let text = diagnostic(&hw, &cfg, None, None, &log, "2026-01-01 12:00");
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

    #[test]
    fn audit_regressions_battery_graph_smbios_warnings() {
        // Percent: 101-254 and 255 are unknown, never clamped full.
        assert_eq!(battery_percent_from_raw(0), Some(0));
        assert_eq!(battery_percent_from_raw(100), Some(100));
        assert_eq!(battery_percent_from_raw(101), None);
        assert_eq!(battery_percent_from_raw(254), None);
        assert_eq!(battery_percent_from_raw(255), None);
        // Rate plausibility at the reader, overflow placeholder incl.
        assert_eq!(
            battery_rate_from_raw(-15_000, true, false),
            (Some(15.0), None)
        );
        assert_eq!(
            battery_rate_from_raw(45_000, false, true),
            (None, Some(45.0))
        );
        assert_eq!(battery_rate_from_raw(i32::MIN, true, false), (None, None));
        assert_eq!(battery_rate_from_raw(-2_000_000, true, false), (None, None));
        assert_eq!(battery_rate_from_raw(-15_000, false, true), (None, None));
        // Dual packs sum; a partial pack makes totals unknown.
        let packs = [
            BatteryPack {
                design_mwh: Some(50_000),
                full_mwh: Some(45_000),
                cycles: Some(100),
                temperature_tenths_c: Some(300),
            },
            BatteryPack {
                design_mwh: Some(30_000),
                full_mwh: Some(24_000),
                cycles: Some(200),
                temperature_tenths_c: Some(350),
            },
        ];
        let agg = aggregate_battery_packs(&packs);
        assert_eq!(agg.design_mwh, Some(80_000));
        assert_eq!(agg.full_mwh, Some(69_000));
        assert_eq!(agg.cycles, Some(200));
        assert_eq!(agg.temperature_tenths_c, Some(350));
        assert_eq!(battery_health_percent(&agg), Some(86));
        let partial = [packs[0], BatteryPack::default()];
        assert_eq!(aggregate_battery_packs(&partial).full_mwh, None);
        // Rates sum across packs; idle pack does not poison, an
        // unreadable pack makes the total unknown.
        assert_eq!(
            aggregate_battery_rates(&[(Some(10.0), None, true), (Some(5.0), None, true)]),
            (Some(15.0), None)
        );
        assert_eq!(
            aggregate_battery_rates(&[(Some(10.0), None, true), (None, None, true)]),
            (Some(10.0), None)
        );
        assert_eq!(
            aggregate_battery_rates(&[(Some(10.0), None, true), (None, None, false)]),
            (None, None)
        );
        // Graph axis includes the interpolated left edge.
        let buffer = SampleBuffer {
            points: vec![(0.0, 100.0), (70.0, 10.0), (80.0, 10.0)],
            capacity: 600,
        };
        // Window 60 s ending at 80 starts at 20: left edge is
        // 100 + (10-100) * 20/70 = about 74.3, above in-window max 10.
        let max = graph_window_max(&buffer, 80.0, 60.0);
        assert!(max > 74.0 && max < 75.0, "{max}");
        // Partial SMBIOS locators: exact channel count stays unknown.
        let table = [
            type17_locators(16384, 5200, "DDR5_A1", "BANK 0"),
            type17_locators(16384, 5200, "DIMM 2", "BANK 1"),
        ]
        .concat();
        assert_eq!(parse_smbios(&table).ram_channels, None);
        // Warnings compare brightness per source and name the smart
        // Efficient ceiling against an explicit Maximum.
        let cfg = Config {
            maximum_brightness: 100,
            maximum_brightness_battery: 50,
            efficient_brightness_plugged: 60,
            efficient_brightness: 55,
            maximum_refresh_hz: 60,
            efficient_refresh_hz: 0,
            ..Default::default()
        };
        let w = cfg.warnings();
        assert!(
            w.iter().any(
                |x| x.contains("on battery (55%) is higher than Maximum brightness on battery")
            ),
            "{w:?}"
        );
        assert!(
            !w.iter().any(|x| x.contains("plugged in (60%) is higher")),
            "{w:?}"
        );
        assert!(
            w.iter().any(|x| x.contains("smart (up to 120 Hz)")),
            "{w:?}"
        );
        // Unknown UAC prompt level / hiberfile type / TRIM switch is
        // never a healthy pass.
        let hw = Hardware {
            uac_enabled: Some(true),
            uac_never_notify: None,
            hibernate_enabled: Some(true),
            hiberfile_reduced: None,
            delete_notify_policy_disabled: Some(false),
            ntfs_delete_notify_disabled: None,
            storage: StorageKind::Nvme,
            ..Default::default()
        };
        let healthy = healthy_checks(&hw);
        assert!(
            !healthy.iter().any(|x| x.contains("User Account Control")),
            "{healthy:?}"
        );
        assert!(
            !healthy.iter().any(|x| x.contains("Hibernate")),
            "{healthy:?}"
        );
        assert!(!healthy.iter().any(|x| x.contains("TRIM")), "{healthy:?}");
        let summary = hw.summary_lines().join("\n");
        assert!(summary.contains("prompt level unknown"), "{summary}");
        assert!(summary.contains("file type unknown"), "{summary}");
        assert!(
            summary.contains("only one of the two Windows switches"),
            "{summary}"
        );
        // Renamed recorded mode plan still classifies by GUID mode.
        assert_eq!(
            classify_current_recorded("My plan", Some(Mode::Efficient), false, true),
            CurrentMode::Efficient
        );
        assert_eq!(
            classify_current_recorded("My plan", Some(Mode::Efficient), false, false),
            CurrentMode::Mixed
        );
        // Snapshot display rate past 480 Hz validates.
        assert!(validate_snapshot("Maximum", BALANCED_GUID, "", &[], &[], 540).is_ok());
        assert!(validate_snapshot("Maximum", BALANCED_GUID, "", &[], &[], 1001).is_err());
    }

    #[test]
    fn diagnostic_labels_unsaved_config_and_omitted_log() {
        let hw = Hardware::default();
        let cfg = Config::default();
        let log = vec![LogLine::new("hello".into(), LogLevel::Info)];
        let text = diagnostic_full(&hw, &cfg, None, None, &log, "now", true, 42);
        assert!(text.contains("with unsaved Settings edits"), "{text}");
        assert!(
            text.contains("not saved to the file or applied yet"),
            "{text}"
        );
        assert!(
            text.contains("42 earlier session log line(s) omitted"),
            "{text}"
        );
        let text = diagnostic(&hw, &cfg, None, None, &log, "now");
        assert!(!text.contains("unsaved Settings edits"), "{text}");
        assert!(!text.contains("earlier session log"), "{text}");
    }
}
