//! Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.
//!
//! GitHub auto-update: check-only by default, install only on the user's
//! click. HTTPS uses Windows WinHTTP (the OS TLS stack): no external app,
//! no bundled TLS library, no telemetry. The only request is a GET of the
//! public latest-release JSON, plus the release asset the user approves.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

pub const RELEASES_API: &str = "https://api.github.com/repos/iK4w4/AetherMode/releases/latest";

#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex SHA-256 from GitHub's asset digest, when present.
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// Release page on GitHub, for the View release button. Only
    /// this repo's release page for this tag is kept; anything
    /// else falls back to the releases index.
    pub html_url: String,
    /// Installable exe asset, when the release carries one. A
    /// release without it can still be reported (up to date, or
    /// newer with a View release link) instead of erroring the
    /// whole check.
    pub asset: Option<ReleaseAsset>,
}

/// Where View release goes when the API gave no usable page URL.
pub const RELEASES_PAGE: &str = "https://github.com/iK4w4/AetherMode/releases";

/// Parsed version: numeric core plus pre-release identifiers.
/// Build metadata (`+...`) is validated and ignored, as semver
/// requires. Caps keep a crafted tag from allocating a huge core
/// vector or overflowing a component.
struct ParsedVersion {
    core: Vec<u64>,
    pre: Vec<String>,
}

fn parse_version_full(s: &str) -> Option<ParsedVersion> {
    let s = s.trim();
    // Exactly one leading v: "vv1.2.3" is not a version, and
    // stripping both used to parse here yet fail the asset-URL
    // binding later, announcing an update that could never install.
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    if s.is_empty() || s.len() > 64 {
        return None;
    }
    let (s, build) = match s.split_once('+') {
        Some((core, build)) => (core, Some(build)),
        None => (s, None),
    };
    if let Some(build) = build {
        if build.is_empty()
            || build.split('.').any(|id| {
                id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return None;
        }
    }
    let (core, pre) = match s.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (s, None),
    };
    let mut parts = Vec::new();
    for part in core.split('.') {
        if part.is_empty() || part.len() > 9 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        parts.push(part.parse::<u64>().ok()?);
        if parts.len() > 6 {
            return None;
        }
    }
    let pre = match pre {
        None => Vec::new(),
        Some(pre) => {
            // An empty pre-release ("1.2.3-") used to parse and sort
            // before the plain release; it is not a version at all.
            let ids: Vec<String> = pre.split('.').map(str::to_string).collect();
            if ids.len() > 8
                || ids.iter().any(|id| {
                    id.is_empty()
                        || id.len() > 32
                        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            {
                return None;
            }
            ids
        }
    };
    Some(ParsedVersion { core: parts, pre })
}

/// Parse "v1.2.3" / "1.2" / "1.2.3-beta" into comparable parts.
/// A pre-release suffix sorts before the plain release.
pub fn parse_version(s: &str) -> Option<(Vec<u64>, bool)> {
    let parsed = parse_version_full(s)?;
    Some((parsed.core, !parsed.pre.is_empty()))
}

/// Semver pre-release order: numeric identifiers compare
/// numerically and sort before alphanumeric ones; a shorter list
/// sorts first when it is a prefix of the longer. The old
/// bool-only compare called alpha and beta equal, so a beta cut
/// after an alpha was never offered as newer.
fn pre_cmp(a: &[String], b: &[String]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }
    for (x, y) in a.iter().zip(b) {
        if x == y {
            continue;
        }
        let x_num = x.bytes().all(|c| c.is_ascii_digit());
        let y_num = y.bytes().all(|c| c.is_ascii_digit());
        let ord = match (x_num, y_num) {
            (true, true) => {
                // Numeric compare without overflow, any length.
                let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                x.len().cmp(&y.len()).then_with(|| x.cmp(y))
            }
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => x.cmp(y),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.len().cmp(&b.len())
}

pub fn version_cmp(a: &str, b: &str) -> Option<Ordering> {
    let mut pa = parse_version_full(a)?;
    let mut pb = parse_version_full(b)?;
    let n = pa.core.len().max(pb.core.len());
    pa.core.resize(n, 0);
    pb.core.resize(n, 0);
    Some(match pa.core.cmp(&pb.core) {
        Ordering::Equal => pre_cmp(&pa.pre, &pb.pre),
        other => other,
    })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    version_cmp(candidate, current) == Some(Ordering::Greater)
}

/// Pick the installable asset: the exact AetherMode.exe only. Any
/// other exe in a release is not this app and is never installed.
/// A .7z-only release cannot self-install standalone (no archiver is
/// bundled or called), so it is reported honestly instead of faked.
pub fn pick_asset(assets: &[ReleaseAsset]) -> Option<ReleaseAsset> {
    // A usable exact exe wins over an earlier same-named entry
    // with no digest or no size (case-variant duplicates): picking
    // the first blindly failed the install despite a good asset
    // sitting beside it. With none usable, the first exact exe is
    // still reported so the UI can explain why it cannot install.
    let exact = || {
        assets
            .iter()
            .filter(|a| a.name.eq_ignore_ascii_case("AetherMode.exe"))
    };
    exact()
        .find(|a| a.size > 0 && a.sha256.is_some())
        .or_else(|| exact().next())
        .cloned()
}

/// Hosts an update URL may ever name: GitHub's API, release download
/// and asset CDN hosts. Anything else is rejected before any request,
/// so crafted release data cannot point the installer elsewhere.
pub fn update_url_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    matches!(
        host,
        "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
    )
}

/// Path segments of an https URL on an exact host, or None when the
/// URL carries anything that could smuggle a different target:
/// query, fragment, percent-encoding, backslash, whitespace, or a
/// userinfo/port disguise in the host part.
fn url_segments<'a>(url: &'a str, host: &str) -> Option<Vec<&'a str>> {
    if url.contains(['?', '#', '%', '\\', ' ', '\t', '\r', '\n']) {
        return None;
    }
    let rest = url.strip_prefix(&format!("https://{host}/"))?;
    let segments: Vec<&str> = rest.split('/').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return None;
    }
    Some(segments)
}

/// The only installable asset URL: this repo's release download for
/// exactly this tag and exactly AetherMode.exe. A crafted release
/// payload naming another repo, another tag, or another file is
/// dropped before it can be downloaded, however plausible the host.
pub fn release_asset_url_allowed(url: &str, tag: &str) -> bool {
    let Some(segments) = url_segments(url, "github.com") else {
        return false;
    };
    segments.len() == 6
        && segments[0].eq_ignore_ascii_case("iK4w4")
        && segments[1].eq_ignore_ascii_case("AetherMode")
        && segments[2] == "releases"
        && segments[3] == "download"
        && segments[4] == tag
        && segments[5].eq_ignore_ascii_case("AetherMode.exe")
}

/// Same binding from the stored version (tag with or without the
/// leading v), checked again at install time so a Release built
/// anywhere else cannot point the installer at another repo.
fn asset_url_for_version(url: &str, version: &str) -> bool {
    release_asset_url_allowed(url, version)
        || release_asset_url_allowed(url, &format!("v{version}"))
        || release_asset_url_allowed(url, &format!("V{version}"))
}

/// View-release page: this repo's release page for exactly this
/// tag, or the releases index. Anything else falls back.
fn release_page_url_allowed(url: &str, tag: &str) -> bool {
    let Some(segments) = url_segments(url, "github.com") else {
        return false;
    };
    let repo = segments.len() >= 3
        && segments[0].eq_ignore_ascii_case("iK4w4")
        && segments[1].eq_ignore_ascii_case("AetherMode")
        && segments[2] == "releases";
    repo && (segments.len() == 3
        || (segments.len() == 5 && segments[3] == "tag" && segments[4] == tag))
}

/// A redirect hop may go to GitHub's asset CDN (signed, opaque
/// path), stay on the exact API URL, or stay on a bound asset URL
/// of this repo. A hop to any other github.com path — another
/// repo's release included — is refused. The hop is also bound to
/// where it came from: the API check may not wander to the CDN
/// (its body is parsed as release JSON), an asset download may
/// not wander to the API, and a github.com asset hop must keep
/// the exact tag it started from, not just any tag of this repo.
fn redirect_allowed(current: &str, next: &str) -> bool {
    if next == current {
        return update_url_allowed(next);
    }
    let Some(rest) = next.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    let current_is_api = current == RELEASES_API;
    match host {
        "objects.githubusercontent.com" | "release-assets.githubusercontent.com" => {
            !current_is_api && update_url_allowed(next)
        }
        "api.github.com" => current_is_api && next == RELEASES_API,
        "github.com" => {
            if current_is_api {
                return false;
            }
            // Tag of the asset URL we are leaving, when it has one
            // (a CDN hop back to github.com has none to bind to,
            // so any tag of this repo's bound asset path is the
            // best check available there; the digest still gates).
            let current_tag = url_segments(current, "github.com")
                .filter(|seg| seg.len() == 6)
                .map(|seg| seg[4].to_string());
            url_segments(next, "github.com").is_some_and(|segments| {
                segments.len() == 6
                    && segments[0].eq_ignore_ascii_case("iK4w4")
                    && segments[1].eq_ignore_ascii_case("AetherMode")
                    && segments[2] == "releases"
                    && segments[3] == "download"
                    && current_tag.as_deref().is_none_or(|tag| segments[4] == tag)
                    && segments[5].eq_ignore_ascii_case("AetherMode.exe")
            })
        }
        _ => false,
    }
}

pub fn parse_release_json(text: &str) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("release data unreadable: {e}"))?;
    if v.get("draft").and_then(|d| d.as_bool()) == Some(true) {
        return Err("latest release is a draft".into());
    }
    // /releases/latest already excludes pre-releases; if one ever
    // arrives here it is not the stable update this app installs.
    if v.get("prerelease").and_then(|d| d.as_bool()) == Some(true) {
        return Err("latest release is a pre-release".into());
    }
    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or("release has no version tag")?;
    // No surrounding whitespace, no controls, bounded length: the
    // tag becomes the stored version, the banner text and the
    // pending-marker line, and a padded tag used to parse yet
    // never match its own asset URL. The tag itself is not echoed
    // into the error, so a crafted one cannot inject log lines.
    if tag != tag.trim() || tag.len() > 64 || parse_version(tag).is_none() {
        return Err("release tag is not a version".into());
    }
    // Notes are rendered as UI text: strip C0 controls (except
    // newline/tab) and bidi overrides that could spoof the card,
    // then cap. A cap that lands mid-line backs up to the last
    // newline so it cannot slice a **bold** marker in half and
    // leave raw markup on screen.
    let mut notes: String = v
        .get("body")
        .and_then(|b| b.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| {
            !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
                && (!c.is_control() || matches!(c, '\n' | '\t'))
        })
        .take(12001)
        .collect();
    if notes.chars().count() > 12000 {
        notes = notes.chars().take(12000).collect();
        if let Some(cut) = notes.rfind('\n') {
            notes.truncate(cut);
        }
    }
    let mut assets = Vec::new();
    if let Some(list) = v.get("assets").and_then(|a| a.as_array()) {
        for a in list {
            let (Some(name), Some(url)) = (
                a.get("name").and_then(|n| n.as_str()),
                a.get("browser_download_url").and_then(|u| u.as_str()),
            ) else {
                continue;
            };
            // Only the exact exe is ever kept: storing every
            // asset cloned unbounded names/URLs from the payload
            // for files this app would never install.
            if !name.eq_ignore_ascii_case("AetherMode.exe") || !release_asset_url_allowed(url, tag)
            {
                continue;
            }
            let sha256 = a
                .get("digest")
                .and_then(|d| d.as_str())
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|d| d.to_ascii_lowercase())
                .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()));
            assets.push(ReleaseAsset {
                name: name.to_string(),
                url: url.to_string(),
                size: a.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
                sha256,
            });
        }
    }
    // Version first: a missing exe asset must not fail the check
    // when this copy is already up to date, and a newer release
    // without one is still worth announcing with its page link.
    let asset = pick_asset(&assets);
    let html_url = v
        .get("html_url")
        .and_then(|u| u.as_str())
        .filter(|u| release_page_url_allowed(u, tag))
        .unwrap_or(RELEASES_PAGE)
        .to_string();
    Ok(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes,
        html_url,
        asset,
    })
}

// --- Release notes: markdown subset -> styled blocks ---
// Release notes are markdown. Dumping them raw put "##" and "**" on
// screen; parsing the small subset GitHub notes actually use
// (headings, bullets, bold, code, links) lets the About card render
// them as styled text. Anything unrecognised degrades to plain text,
// never to visible markup.

#[derive(Clone, Debug, PartialEq)]
pub struct NoteSpan {
    pub text: String,
    pub bold: bool,
    pub code: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NoteBlock {
    /// "# ..." / "## ..." line, e.g. "What's different since 0.2.0".
    Heading(String),
    /// "### ..." line, e.g. Added / Changed / Fixed.
    Section(String),
    Bullet(Vec<NoteSpan>),
    Para(Vec<NoteSpan>),
}

/// Inline markup: **bold**, `code`, [text](url) -> text, *italic*
/// and _italic_ -> plain. Unclosed markers stay literal text.
pub fn parse_note_spans(text: &str) -> Vec<NoteSpan> {
    let mut spans: Vec<NoteSpan> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    // Char before the current position, for the emphasis boundary
    // rule below: a mark inside a word is literal text.
    let mut prev: Option<char> = None;
    // Once a link scan finds no "](" (or no ")" after it) in the
    // remaining text, no later "[" can form a link either: rest
    // only shrinks. Without this, notes full of unclosed "["
    // rescanned to the end per bracket (quadratic: 14 ms at the
    // 12k notes cap, x4 per doubling).
    let mut link_dead = false;
    while !rest.is_empty() {
        let mut consumed = false;
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**").filter(|&e| e > 0) {
                if !plain.is_empty() {
                    spans.push(NoteSpan {
                        text: std::mem::take(&mut plain),
                        bold: false,
                        code: false,
                    });
                }
                prev = after[..end].chars().last();
                spans.push(NoteSpan {
                    text: after[..end].to_string(),
                    bold: true,
                    code: false,
                });
                rest = &after[end + 2..];
                consumed = true;
            }
        } else if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`').filter(|&e| e > 0) {
                if !plain.is_empty() {
                    spans.push(NoteSpan {
                        text: std::mem::take(&mut plain),
                        bold: false,
                        code: false,
                    });
                }
                prev = after[..end].chars().last();
                spans.push(NoteSpan {
                    text: after[..end].to_string(),
                    bold: false,
                    code: true,
                });
                rest = &after[end + 1..];
                consumed = true;
            }
        } else if rest.starts_with('[') && !link_dead {
            match rest.find("](") {
                Some(close) => match rest[close + 2..].find(')') {
                    Some(end) => {
                        prev = rest[1..close].chars().last();
                        plain.push_str(&rest[1..close]);
                        rest = &rest[close + 2 + end + 1..];
                        consumed = true;
                    }
                    None => link_dead = true,
                },
                None => link_dead = true,
            }
        } else if rest.starts_with('*') || rest.starts_with('_') {
            let mark = rest.chars().next().unwrap();
            let after = &rest[mark.len_utf8()..];
            // Emphasis opens only at a word boundary (start, space
            // or punctuation before the mark) and only when the
            // inner text neither starts nor ends with whitespace.
            // That strips multi-word *italic* / _italic_ while
            // leaving snake_case, 2*3*4 and "2 * 3 * 4" literal:
            // the old rule (no whitespace inside at all) left
            // "*two words*" on screen with its asterisks, and
            // ate the first _ of snake_case.
            let boundary = prev.is_none_or(|c| !c.is_alphanumeric());
            if boundary
                && !after.starts_with(mark)
                && !after.is_empty()
                && !after.chars().next().unwrap().is_whitespace()
            {
                if let Some(end) = after.find(mark).filter(|&e| e > 0) {
                    let inner = &after[..end];
                    if !inner.starts_with(char::is_whitespace)
                        && !inner.ends_with(char::is_whitespace)
                    {
                        prev = inner.chars().last();
                        plain.push_str(inner);
                        rest = &after[end + mark.len_utf8()..];
                        consumed = true;
                    }
                }
            }
        }
        if !consumed {
            let ch = rest.chars().next().unwrap();
            prev = Some(ch);
            plain.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    if !plain.is_empty() {
        spans.push(NoteSpan {
            text: plain,
            bold: false,
            code: false,
        });
    }
    spans
}

/// Whole notes -> blocks. Wrapped continuation lines join the bullet
/// or paragraph above them; blank lines, rules and HTML comments are
/// dropped. Heading text is plain (markup stripped).
pub fn parse_notes(notes: &str) -> Vec<NoteBlock> {
    let mut blocks: Vec<NoteBlock> = Vec::new();
    // A blank line (or rule) ends the block above: the old parser
    // dropped blanks outright, so a plain paragraph after a blank
    // line was glued onto the bullet above it as a "continuation".
    let mut separated = true;
    for raw in notes.lines() {
        let line = raw.trim();
        if line.is_empty() || line == "---" || line == "***" || line.starts_with("<!--") {
            separated = true;
            continue;
        }
        let plain_of = |t: &str| {
            parse_note_spans(t)
                .into_iter()
                .map(|s| s.text)
                .collect::<String>()
                .trim()
                .to_string()
        };
        // ATX headings of any level: "#### x" used to fall through
        // to a paragraph with its hashes on screen.
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        let heading = if (1..=6).contains(&hashes) {
            line[hashes..].strip_prefix(' ').map(|t| (hashes, t.trim()))
        } else {
            None
        };
        // "- [ ] task" / "- [x] task": the checkbox is markup.
        let bullet_text = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("+ "))
            .map(|t| {
                let t = t.trim();
                t.strip_prefix("[ ] ")
                    .or_else(|| t.strip_prefix("[x] "))
                    .or_else(|| t.strip_prefix("[X] "))
                    .unwrap_or(t)
            });
        // "1. item" / "2) item" ordered lists are bullets too;
        // before, they merged into the block above as prose.
        let ordered_text = {
            let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
            if (1..=3).contains(&digits) {
                line[digits..]
                    .strip_prefix(". ")
                    .or_else(|| line[digits..].strip_prefix(") "))
                    .map(str::trim)
            } else {
                None
            }
        };
        if let Some((level, t)) = heading {
            if level <= 2 {
                blocks.push(NoteBlock::Heading(plain_of(t)));
            } else {
                blocks.push(NoteBlock::Section(plain_of(t)));
            }
        } else if let Some(t) = bullet_text.or(ordered_text) {
            blocks.push(NoteBlock::Bullet(parse_note_spans(t)));
        } else {
            // Blockquote marker is markup, not text, and a quote
            // is its own block, never a bullet continuation.
            let (text, is_quote) = match line.strip_prefix("> ") {
                Some(t) => (t, true),
                None => (line, false),
            };
            let extra = parse_note_spans(text);
            match blocks.last_mut() {
                // Continuation of the block above (wrapped
                // bullet/para) only with no blank line between.
                Some(NoteBlock::Bullet(spans) | NoteBlock::Para(spans))
                    if !separated && !is_quote =>
                {
                    spans.push(NoteSpan {
                        text: " ".into(),
                        bold: false,
                        code: false,
                    });
                    spans.extend(extra);
                }
                _ => blocks.push(NoteBlock::Para(extra)),
            }
        }
        separated = false;
    }
    blocks
}

// --- Notification policy ---
// Ask once per version with a banner; after Later, that version only
// keeps the quiet About badge. A newer version banners again. A
// release older than the dismissed version never banners: a yanked
// release or a stale feed serving an older tag is not a new update,
// and the user already said Later to something newer. With update
// checks off there is no nag at all, unless the user just asked by
// hand (manual check), which always answers.

pub fn update_banner_visible(
    release_version: Option<&str>,
    dismissed_version: &str,
    checks_enabled: bool,
    found_manually: bool,
) -> bool {
    let Some(version) = release_version else {
        return false;
    };
    if !dismissed_version.is_empty() {
        match version_cmp(version, dismissed_version) {
            // Same version, or an older one than the user already
            // dismissed: no banner, manual check included.
            Some(Ordering::Less) | Some(Ordering::Equal) => return false,
            Some(Ordering::Greater) => {}
            // Unparseable tags fall back to the plain string
            // comparison, so a weird tag never silences a real update.
            None => {
                if version == dismissed_version {
                    return false;
                }
            }
        }
    }
    checks_enabled || found_manually
}

/// The About badge stays while any newer release is waiting,
/// dismissed or not, so the update is findable without nagging.
pub fn update_badge_visible(release_version: Option<&str>) -> bool {
    release_version.is_some()
}

/// Download/install phases the UI reports, in order. Progress is
/// real bytes read over the asset size from the release data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UpdateProgress {
    Downloading { done: u64, total: u64 },
    Verifying,
    Installing,
}

// --- SHA-256 (small, self-contained; verified against known vectors) ---
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    // Hash the input in place; only the final partial block is
    // materialized with its padding. Copying the whole download
    // (7.5 MB) just to append padding was pure allocation.
    let (full, tail) = data.as_chunks::<64>();
    let mut padded = [0u8; 128];
    padded[..tail.len()].copy_from_slice(tail);
    padded[tail.len()] = 0x80;
    let padded_len = if tail.len() < 56 { 64 } else { 128 };
    padded[padded_len - 8..padded_len].copy_from_slice(&bit_len.to_be_bytes());
    for chunk in full.iter().chain(padded[..padded_len].as_chunks::<64>().0) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

pub fn verify_download(bytes: &[u8], asset: &ReleaseAsset) -> Result<(), String> {
    // No digest, no install: size and MZ magic alone never prove the
    // download is the release asset.
    let Some(want) = &asset.sha256 else {
        return Err(
            "release asset has no SHA-256 digest, so the download cannot be verified; not installed"
                .into(),
        );
    };
    if asset.size == 0 || bytes.len() as u64 != asset.size {
        return Err(format!(
            "download size mismatch: got {} bytes, release says {}",
            bytes.len(),
            asset.size
        ));
    }
    if bytes.len() < 2 || &bytes[..2] != b"MZ" {
        return Err("download is not a Windows exe".into());
    }
    // Case-insensitive: the pre-download gate accepts any hex
    // case, so an uppercase digest used to pass that gate, spend
    // the whole download, then fail here against the lowercase
    // computed hash.
    if !sha256_hex(bytes).eq_ignore_ascii_case(want) {
        return Err("download SHA-256 does not match the release digest".into());
    }
    Ok(())
}

/// Read a small marker/pointer file with a hard cap and BOM
/// tolerance: an unbounded read of a planted huge file, or a BOM
/// from a text editor, must not break or hang the update flow.
pub fn read_small_text(path: &Path, cap: usize) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    // Saturating: cap == usize::MAX used to overflow the +1
    // (panic in debug, wrap to take(0) in release).
    file.take((cap as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > cap {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_string())
}

/// Write a marker file without following a pre-planted symlink:
/// a link at the marker path is removed first, then the file is
/// published atomically (temp + fsync + rename), so a power cut
/// can never leave a truncated marker behind — the old in-place
/// truncate-then-write is exactly what left the corrupt markers
/// run 21 had to recover from. A non-file at the path is refused.
fn write_marker(path: &Path, text: &str) -> Result<(), String> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            std::fs::remove_file(path)
                .map_err(|e| format!("could not replace marker link {}: {e}", path.display()))?;
        } else if !meta.is_file() {
            return Err(format!("marker path {} is not a file", path.display()));
        }
    }
    crate::platform::write_atomic(path, text)
        .map_err(|e| format!("could not write marker {}: {e}", path.display()))
}

pub fn old_exe_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(".old");
    PathBuf::from(s)
}

/// Why replacing the exe failed, typed so callers never string-
/// match the message to learn whether the original survived.
#[derive(Debug)]
pub enum ReplaceExeError {
    /// Nothing was changed, or the original was restored: the exe
    /// at the original path is intact.
    Intact(String),
    /// The new exe could not be installed AND the original could
    /// not be restored: the previous exe sits at the .old path
    /// and the rollback marker must stay for the next launch.
    RestoreFailed(String),
}

impl ReplaceExeError {
    pub fn message(&self) -> &str {
        match self {
            ReplaceExeError::Intact(message) | ReplaceExeError::RestoreFailed(message) => message,
        }
    }

    pub fn exe_intact(&self) -> bool {
        matches!(self, ReplaceExeError::Intact(_))
    }
}

impl std::fmt::Display for ReplaceExeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

/// Replace `exe` with `new_exe`: running exe -> .old, new -> exe.
/// On any failure the original is restored. Caller restarts afterwards;
/// the .old file is cleaned on next launch (it is the running image
/// until then, so it cannot be deleted now).
pub fn replace_exe(exe: &Path, new_exe: &Path) -> Result<(), ReplaceExeError> {
    replace_exe_with_restore(exe, new_exe, |old, exe| std::fs::rename(old, exe))
}

/// replace_exe with the restore step injectable, so the restore-
/// failure path (original stranded at .old) is testable without
/// racing filesystem permissions mid-swap.
fn replace_exe_with_restore(
    exe: &Path,
    new_exe: &Path,
    restore: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), ReplaceExeError> {
    let old = old_exe_path(exe);
    let marker = old_marker_path(exe);
    let marker_ours =
        read_small_text(&marker, 1024).is_some_and(|text| text.trim() == "aethermode update");
    // An unmarked .old file is not ours to delete: it may be the
    // user's own copy. Stop before touching anything and name it.
    if old.exists() && !marker_ours {
        return Err(ReplaceExeError::Intact(format!(
            "{} already exists and was not left by an update; move or delete it, then retry. Nothing was changed",
            old.display()
        )));
    }
    if old.exists() {
        std::fs::remove_file(&old).map_err(|e| {
            ReplaceExeError::Intact(format!(
                "could not remove previous update copy {}: {e}",
                old.display()
            ))
        })?;
    }
    // Marker first, so a crash after the rename still proves the
    // .old file is ours; a marker failure aborts before the exe
    // moves, never after.
    write_marker(&marker, "aethermode update").map_err(ReplaceExeError::Intact)?;
    if let Err(e) = std::fs::rename(exe, &old) {
        if !marker_ours {
            let _ = std::fs::remove_file(&marker);
        }
        return Err(ReplaceExeError::Intact(format!(
            "could not move current exe aside: {e}"
        )));
    }
    match std::fs::rename(new_exe, exe).or_else(|_| {
        // Cross-volume fallback: copy, then flush the copy to
        // disk before the pending marker is written. A plain copy
        // can sit in cache while the synced marker is durable, so
        // a power cut left a truncated exe the rollback attempts
        // could never run from (the loader fails before our code).
        std::fs::copy(new_exe, exe).and_then(|_| {
            std::fs::OpenOptions::new()
                .write(true)
                .open(exe)
                .and_then(|f| f.sync_all())
        })?;
        let _ = std::fs::remove_file(new_exe);
        Ok::<(), std::io::Error>(())
    }) {
        Ok(()) => Ok(()),
        Err(e) => {
            // Restore, and say plainly if the restore itself failed
            // instead of claiming the original is back.
            let _ = std::fs::remove_file(exe);
            match restore(&old, exe) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&marker);
                    Err(ReplaceExeError::Intact(format!(
                        "could not install new exe, original restored: {e}"
                    )))
                }
                Err(restore) => Err(ReplaceExeError::RestoreFailed(format!(
                    "could not install new exe ({e}) and could not restore the original ({restore}); the previous exe is at {} - rename it back to {}",
                    old.display(),
                    exe.display()
                ))),
            }
        }
    }
}
fn old_marker_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(".old.marker");
    PathBuf::from(s)
}

/// Delete the previous exe left by an update, only when the update
/// itself left its marker: a user file that happens to share the
/// .old name is never deleted.
pub fn cleanup_old_exe() {
    if let Ok(exe) = std::env::current_exe() {
        cleanup_old_exe_at(&exe);
    }
}

fn cleanup_old_exe_at(exe: &Path) {
    let marker = old_marker_path(exe);
    let ours =
        read_small_text(&marker, 1024).is_some_and(|text| text.trim() == "aethermode update");
    if !ours {
        return;
    }
    let old = old_exe_path(exe);
    // The marker goes only when the old exe is actually gone:
    // removing it after a failed delete orphaned the .old file
    // forever, with no proof left that it was ours.
    if !old.exists() || std::fs::remove_file(&old).is_ok() {
        let _ = std::fs::remove_file(marker);
    }
}

/// Minimum age of a staged update file before the startup sweep
/// removes it: an hour, so a download still running in another copy
/// (or a pid reused since the crash) is never mistaken for a dead one.
pub const STAGED_UPDATE_MIN_AGE_SECS: u64 = 3600;

/// Delete staged update exes left behind by a crashed or killed
/// update: `download_and_install_progress` writes
/// `AetherMode-update/AetherMode-new-<pid>-<n>.exe` and only removes
/// it on the success path, so an interrupted update leaves a
/// multi-MB exe beside the user's exe forever, one per attempt.
/// Swept on the first rendered frame, next to the `.old` cleanup.
pub fn cleanup_stale_staged_updates() {
    if let Ok(exe) = std::env::current_exe() {
        cleanup_stale_staged_updates_at(
            &exe,
            std::time::SystemTime::now(),
            std::time::Duration::from_secs(STAGED_UPDATE_MIN_AGE_SECS),
        );
    }
}

fn cleanup_stale_staged_updates_at(
    exe: &Path,
    now: std::time::SystemTime,
    min_age: std::time::Duration,
) {
    let own_pid = std::process::id() as u64;
    let aged = |meta: &std::fs::Metadata| {
        meta.modified()
            .is_ok_and(|mtime| now.duration_since(mtime).is_ok_and(|age| age >= min_age))
    };
    // Marker temp files: write_atomic publishes through
    // `<marker>.tmp-<pid>-<n>` beside the exe, and a crash or
    // power cut mid-write leaves one behind. The platform sweep's
    // known-name list does not cover the update markers, so they
    // piled up beside the exe forever. Same age/pid rules as the
    // staged exes; the scan is capped so a huge exe folder cannot
    // stall the first frame.
    if let (Some(parent), Some(exe_name)) = (exe.parent(), exe.file_name().and_then(|n| n.to_str()))
    {
        let prefixes = [
            format!("{exe_name}.old.marker.tmp-"),
            format!("{exe_name}.update-pending.tmp-"),
        ];
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries.flatten().take(8192) {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                let Some(rest) = prefixes.iter().find_map(|pre| name.strip_prefix(pre)) else {
                    continue;
                };
                let Some((pid_s, n_s)) = rest.split_once('-') else {
                    continue;
                };
                let (Ok(pid), Ok(_n)) = (pid_s.parse::<u64>(), n_s.parse::<u64>()) else {
                    continue;
                };
                if pid == own_pid {
                    continue;
                }
                if entry.metadata().is_ok_and(|meta| aged(&meta)) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    let Some(dir) = exe.parent().map(|p| p.join("AetherMode-update")) else {
        return;
    };
    // A symlink/junction at the staging folder points the sweep
    // at some other folder's files: never follow it. (The install
    // path refuses it too; see download_and_install_progress.)
    if std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten().take(4096) {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        // Exact staged pattern only: anything else in that folder
        // is a user file and is never touched.
        let Some(rest) = name.strip_prefix("AetherMode-new-") else {
            continue;
        };
        let Some(rest) = rest.strip_suffix(".exe") else {
            continue;
        };
        let mut parts = rest.split('-');
        let (Some(pid_s), Some(n_s), None) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let (Ok(pid), Ok(_n)) = (pid_s.parse::<u64>(), n_s.parse::<u64>()) else {
            continue;
        };
        // Never our own process's file: a download in this process
        // cannot exist at first frame, but a second copy's can.
        if pid == own_pid {
            continue;
        }
        // Only aged files: a fresh file may belong to a download
        // still running in another copy, and a future mtime (clock
        // skew, planted file) is never treated as old.
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !aged(&meta) {
            continue;
        }
        let _ = std::fs::remove_file(entry.path());
    }
    // Empty afterwards: take the folder too, best effort.
    let _ = std::fs::remove_dir(&dir);
}

// --- Update relaunch: pending marker + rollback ---
// Sequence: old copy downloads, verifies, writes this marker,
// swaps exe (old -> .old, new -> exe), spawns the new exe with
// UPDATED_ARG, then closes cleanly. The new copy waits for the
// single-instance mutex (platform::already_running), starts, and on
// its first rendered frame clears the marker and deletes .old. If
// the new exe cannot start, the marker survives: each launch bumps
// its attempt count, and after MAX_UPDATE_ATTEMPTS launches that
// never reached a first frame, the launch rolls back to .old and
// spawns that instead. Never an "already open" dead end, never a
// silently broken install.

pub const MAX_UPDATE_ATTEMPTS: u32 = 3;

fn pending_marker_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(".update-pending");
    PathBuf::from(s)
}

/// Marker content: our prefix, target version, launch attempts,
/// and an optional "confirmed" line once the new copy rendered a
/// frame. Anything else at that path is not ours and is never
/// acted on.
pub fn write_pending_marker(exe: &Path, version: &str) -> Result<(), String> {
    write_marker(
        &pending_marker_path(exe),
        &format!("aethermode update pending\n{version}\n0\n"),
    )
}

fn read_pending_marker(exe: &Path) -> Option<(String, u32, bool)> {
    let text = read_small_text(&pending_marker_path(exe), 1024)?;
    let mut lines = text.lines();
    if lines.next()?.trim() != "aethermode update pending" {
        return None;
    }
    let version = lines.next()?.trim().to_string();
    // A marker naming no real version is garbled, not a pending
    // update to count attempts against: route it through the
    // corrupt-marker rollback instead.
    parse_version(&version)?;
    let attempts = lines.next()?.trim().parse::<u32>().ok()?;
    let confirmed = lines.next().is_some_and(|l| l.trim() == "confirmed");
    Some((version, attempts, confirmed))
}

/// The marker file starts with our prefix but the rest does not
/// parse: an old marker truncated mid-write by the pre-atomic
/// `write_marker` (or a cut while an older build wrote one) leaves
/// exactly this behind, and it must not be mistaken for "no marker":
/// that would silently disable the rollback safety net.
fn pending_marker_is_ours(exe: &Path) -> bool {
    // Read only the first bytes, as bytes: a marker padded past
    // the 1024 cap or carrying invalid UTF-8 after our first line
    // used to read as "not ours", silently disabling rollback
    // while cleanup deleted the .old copy it would roll back to.
    use std::io::Read;
    let Ok(file) = std::fs::File::open(pending_marker_path(exe)) else {
        return false;
    };
    let mut buf = Vec::new();
    if file.take(256).read_to_end(&mut buf).is_err() {
        return false;
    }
    let buf = buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf);
    let first_line = buf.split(|b| *b == b'\n').next().unwrap_or(&[]);
    // A first line longer than the window cannot be our prefix.
    (buf.len() < 256 || buf.contains(&b'\n'))
        && first_line
            .iter()
            .map(|b| *b as char)
            .collect::<String>()
            .trim()
            == "aethermode update pending"
}

/// Rollback backup state, distinguishing "provably nothing to roll
/// back to" from "could not tell" (locked/unreadable marker, metadata
/// error). Only the former may clear the pending marker; treating a
/// transient read failure as absence abandoned a valid marked backup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RollbackBackup {
    Ours,
    Absent,
    Unknown,
}

fn rollback_backup_state(exe: &Path) -> RollbackBackup {
    let old = old_exe_path(exe);
    let marker = old_marker_path(exe);
    match old.try_exists() {
        Ok(false) => return RollbackBackup::Absent,
        Ok(true) => {}
        Err(_) => return RollbackBackup::Unknown,
    }
    match read_small_text(&marker, 1024) {
        Some(text) if text.trim() == "aethermode update" => RollbackBackup::Ours,
        Some(_) => RollbackBackup::Absent,
        None => match marker.try_exists() {
            // Marker file exists but could not be read (locked,
            // oversized, invalid UTF-8): unknown, keep the guard.
            Ok(true) => RollbackBackup::Unknown,
            Ok(false) => RollbackBackup::Absent,
            Err(_) => RollbackBackup::Unknown,
        },
    }
}

/// Called once per launch before the UI starts. Returns true when
/// this launch rolled back to the previous exe (caller spawns the
/// restored exe with UPDATED_ARG and exits without opening a window).
pub fn update_launch_attempt(exe: &Path) -> bool {
    let Some((version, attempts, confirmed)) = read_pending_marker(exe) else {
        if pending_marker_is_ours(exe) {
            // Our marker, but truncated or garbled (cut mid-write):
            // roll back if there is a previous exe to go back to,
            // else clear the stale marker instead of leaving it
            // forever. A failed rollback keeps the marker so the
            // next launch retries it.
            if rollback_to_old(exe) {
                return true;
            }
            if rollback_backup_state(exe) == RollbackBackup::Absent {
                let _ = std::fs::remove_file(pending_marker_path(exe));
            }
        }
        return false;
    };
    if confirmed {
        // A previous launch reached its first frame but could not
        // delete the marker: the update works, never roll it back.
        let _ = std::fs::remove_file(pending_marker_path(exe));
        return false;
    }
    let attempts = attempts.saturating_add(1);
    if attempts > MAX_UPDATE_ATTEMPTS && rollback_backup_state(exe) == RollbackBackup::Absent {
        // Nothing left to roll back to: clear the stale marker
        // instead of bumping it forever.
        let _ = std::fs::remove_file(pending_marker_path(exe));
        return false;
    }
    if attempts <= MAX_UPDATE_ATTEMPTS {
        if let Err(e) = write_attempt_marker(exe, &version, attempts) {
            // The attempt count cannot be recorded, so this
            // launch cannot be counted: silently continuing would
            // let a broken update retry forever with no rollback.
            // Log it and roll back now instead; with nothing to
            // roll back to, the log is the record and the launch
            // proceeds (a working update still confirms itself).
            eprintln!(
                "AetherMode update: could not record launch attempt {attempts} for {version}: {e}"
            );
            return rollback_to_old(exe);
        }
        return false;
    }
    rollback_to_old(exe)
}

/// Record one launch attempt in the pending marker. Failure is
/// returned, never swallowed: the caller decides the fail-safe.
fn write_attempt_marker(exe: &Path, version: &str, attempts: u32) -> Result<(), String> {
    write_marker(
        &pending_marker_path(exe),
        &format!("aethermode update pending\n{version}\n{attempts}\n"),
    )
}

/// Restore .old as the exe. The failed new exe is kept beside it as
/// .failed (never deleted blind), the marker is cleared.
pub fn rollback_to_old(exe: &Path) -> bool {
    let old = old_exe_path(exe);
    // Ownership first: an unmarked .old is the user's own file and
    // is never moved over the exe, whatever a pending marker says.
    let ours = read_small_text(&old_marker_path(exe), 1024)
        .is_some_and(|text| text.trim() == "aethermode update");
    if !ours || !old.exists() {
        return false;
    }
    // Keep the failed exe beside the restored one, under the first
    // free .failed name: an existing .failed file is never deleted
    // blind, it may be the user's own copy. Once all 999 numbered
    // slots are taken the loop ends on a name that still exists, and
    // renaming onto it would fail on Windows (or silently overwrite
    // it elsewhere) and abort the whole rollback, leaving the broken
    // new exe in place — so the exhausted case falls back to a
    // pid+timestamp name that cannot collide with any numbered slot.
    let failed = {
        let mut candidate = exe.as_os_str().to_os_string();
        candidate.push(".failed");
        let mut path = PathBuf::from(candidate);
        let mut n = 2u32;
        while path.exists() && n < 1000 {
            let mut candidate = exe.as_os_str().to_os_string();
            candidate.push(format!(".failed{n}"));
            path = PathBuf::from(candidate);
            n += 1;
        }
        if path.exists() {
            let mut n = 0u32;
            loop {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let mut candidate = exe.as_os_str().to_os_string();
                candidate.push(format!(".failed-{}-{nanos}-{n}", std::process::id()));
                path = PathBuf::from(candidate);
                if !path.exists() {
                    break;
                }
                n += 1;
            }
        }
        path
    };
    if std::fs::rename(exe, &failed).is_err() {
        return false;
    }
    if std::fs::rename(&old, exe).is_err() {
        // Put the new exe back rather than leave no exe at all.
        let _ = std::fs::rename(&failed, exe);
        return false;
    }
    let _ = std::fs::remove_file(pending_marker_path(exe));
    let _ = std::fs::remove_file(old_marker_path(exe));
    true
}

/// First frame rendered after an update: the new version works, so
/// the pending marker and the previous exe can go.
pub fn confirm_update_started() {
    if let Ok(exe) = std::env::current_exe() {
        confirm_update_started_at(&exe);
    }
    cleanup_old_exe();
    cleanup_stale_staged_updates();
}

fn confirm_update_started_at(exe: &Path) {
    let marker = pending_marker_path(exe);
    if std::fs::remove_file(&marker).is_err() {
        // Marker stuck (locked file): record confirmation inside
        // it, so later launches never roll back a working update
        // just because the marker could not be deleted.
        if let Some((version, attempts, _)) = read_pending_marker(exe) {
            if let Err(e) = write_marker(
                &marker,
                &format!("aethermode update pending\n{version}\n{attempts}\nconfirmed\n"),
            ) {
                // Not silent: without the confirmation a later
                // launch counts attempts against a working update.
                eprintln!("AetherMode update: could not confirm {version} in its marker: {e}");
            }
        }
    }
}

/// Spawn the freshly installed exe. UPDATED_ARG tells it to wait for
/// this copy to close and free the single-instance mutex.
pub fn relaunch_updated(exe: &Path) -> Result<(), String> {
    std::process::Command::new(exe)
        .arg(crate::core::UPDATED_ARG)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not reopen the updated app: {e}"))
}

pub fn check_latest() -> Result<Release, String> {
    let body = https_get(RELEASES_API, 2 * 1024 * 1024, 0, &mut |_, _| {})?;
    let text = String::from_utf8(body).map_err(|_| "release data is not text".to_string())?;
    parse_release_json(&text)
}

/// Read at most `cap + 1` bytes, so an oversized file is a size
/// mismatch for verify_download, not an unbounded allocation.
fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Download + verify + install, reporting real phases: bytes downloaded over the asset size,
/// then verifying, then installing. The UI shows these instead of a
/// dead "Downloading..." label with no end in sight.
pub fn download_and_install_progress(
    release: &Release,
    progress: &mut dyn FnMut(UpdateProgress),
) -> Result<PathBuf, String> {
    let asset = release.asset.as_ref().ok_or(
        "this release has no AetherMode.exe asset to install; use View release to download it by hand",
    )?;
    // Defense in depth: the UI only offers newer releases, but
    // the installer itself must never install the same or an
    // older version over this copy (a stale Release held across
    // a manual reinstall, or a caller bug, would downgrade).
    if !is_newer(&release.version, crate::core::APP_VERSION) {
        return Err(format!(
            "release {} is not newer than this copy ({}); nothing was downloaded",
            release.version,
            crate::core::APP_VERSION
        ));
    }
    // Fail before any bytes move: an asset URL outside this
    // repo's release download for this version, a missing digest
    // or an implausible size is knowable from the release data,
    // and a full download wasted on a slow link is not.
    if !asset.name.eq_ignore_ascii_case("AetherMode.exe")
        || !asset_url_for_version(&asset.url, &release.version)
    {
        return Err(
            "this release asset does not point at AetherMode.exe in the iK4w4/AetherMode releases, so it was not downloaded"
                .into(),
        );
    }
    if asset
        .sha256
        .as_deref()
        .is_none_or(|d| d.len() != 64 || !d.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(
            "this release asset carries no SHA-256 digest, so it cannot be installed safely; use View release to download it by hand"
                .into(),
        );
    }
    if asset.size == 0 || asset.size > 64 * 1024 * 1024 {
        return Err(format!(
            "this release asset size ({} bytes) is not plausible for AetherMode.exe; nothing was downloaded",
            asset.size
        ));
    }
    let total = asset.size;
    progress(UpdateProgress::Downloading { done: 0, total });
    let bytes = https_get(&asset.url, total as usize, total, &mut |done, total| {
        progress(UpdateProgress::Downloading { done, total });
    })?;
    progress(UpdateProgress::Verifying);
    verify_download(&bytes, asset)?;
    let exe = std::env::current_exe().map_err(|e| format!("own exe path unknown: {e}"))?;
    let dir = exe
        .parent()
        .ok_or("own exe has no folder")?
        .join("AetherMode-update");
    // A symlink/junction at the staging folder would stage the
    // exe into some other folder (and the cleanup sweep would
    // follow it too): refuse it instead of creating through it.
    if std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(format!(
            "update folder {} is a link, not a folder; remove it, then retry. Nothing was changed",
            dir.display()
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("update folder: {e}"))?;
    if std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(format!(
            "update folder {} is a link, not a folder; remove it, then retry. Nothing was changed",
            dir.display()
        ));
    }
    // Unique staging name, created exclusively: a pre-planted file
    // at a predictable path is never written through. Retry the
    // next counter value on a collision — a leftover staged file
    // from a crashed copy whose pid was reused used to fail the
    // whole install on the first click.
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut staged = PathBuf::new();
    let mut staged_created = false;
    let mut write_staged: Result<(), String> = Err("write update: no staging name".into());
    for _ in 0..64 {
        staged = dir.join(format!(
            "AetherMode-new-{}-{}.exe",
            std::process::id(),
            STAGE_COUNTER.fetch_add(1, AtomicOrdering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
        {
            Ok(mut file) => {
                staged_created = true;
                write_staged = file
                    .write_all(&bytes)
                    .and_then(|()| file.sync_all())
                    .map_err(|e| format!("write update: {e}"));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                write_staged = Err(format!("write update: {e}"));
                break;
            }
        }
    }
    if let Err(e) = write_staged {
        // Only a file this process created is removed: when all
        // staging names collided, `staged` names a pre-existing
        // file that is not ours to delete.
        if staged_created {
            let _ = std::fs::remove_file(&staged);
        }
        let _ = std::fs::remove_dir(&dir);
        return Err(e);
    }
    // Re-verify the staged file from disk, not just the bytes in
    // memory, so what gets installed is what was checked. Every
    // failure from here removes the staged file: a failed install
    // must not leave a multi-MB exe beside the user's exe.
    // Capped read: fs::read of a staged file swapped or grown
    // after the write was an unbounded allocation.
    let staged_bytes = match read_capped(&staged, asset.size) {
        Ok(bytes) => bytes,
        Err(e) => {
            let _ = std::fs::remove_file(&staged);
            let _ = std::fs::remove_dir(&dir);
            return Err(format!("read staged update: {e}"));
        }
    };
    if let Err(e) = verify_download(&staged_bytes, asset) {
        let _ = std::fs::remove_file(&staged);
        let _ = std::fs::remove_dir(&dir);
        return Err(e);
    }
    progress(UpdateProgress::Installing);
    install_staged_update(&exe, &staged, &dir, &release.version)
}

/// Install a verified staged exe and write its rollback marker.
/// Any failure removes the staged file (when it still exists) and
/// the staging folder, so retries never accumulate staged exes.
fn install_staged_update(
    exe: &Path,
    staged: &Path,
    dir: &Path,
    version: &str,
) -> Result<PathBuf, String> {
    let result = (|| -> Result<PathBuf, String> {
        // The pending marker is what rolls back a new exe that
        // cannot start, so it is written BEFORE the swap: a crash
        // or power cut between swap and marker used to leave the
        // new exe installed with no rollback guard. A marker
        // failure now aborts before anything moves, and a crash
        // before the swap is harmless: the old exe's first frame
        // confirms and clears the marker, and with no marked .old
        // copy there is nothing to roll back to.
        write_pending_marker(exe, version).map_err(|e| {
            format!("the update rollback marker could not be written ({e}); nothing was changed")
        })?;
        if let Err(e) = replace_exe(exe, staged) {
            // Clear the marker only when the original is provably
            // back: no marked .old copy remains. A restore failure
            // leaves the marked .old beside a missing/partial exe,
            // and deleting the marker there disabled the rollback
            // that could still rescue it on the next launch.
            let exe_intact = matches!(exe.try_exists(), Ok(true)) && e.exe_intact();
            if exe_intact {
                let _ = std::fs::remove_file(pending_marker_path(exe));
            }
            return Err(e.message().to_string());
        }
        Ok(exe.to_path_buf())
    })();
    // Always: on the rename path the staged name is already gone,
    // on the cross-volume copy path a leftover staged exe (its
    // removal there is best-effort) must not sit beside the exe
    // until the hour-old sweep.
    let _ = std::fs::remove_file(staged);
    let _ = std::fs::remove_dir(dir);
    result
}

/// Resolve a redirect `Location` against the current update URL.
/// Absolute https URLs pass through unchanged; absolute and relative
/// paths resolve against the current host and directory. Anything
/// else — http downgrades, scheme-relative URLs, `..` escapes, empty
/// values — is refused. The result is always re-checked with
/// `redirect_allowed` before any request is made.
pub fn resolve_redirect_url(current: &str, location: &str) -> Option<String> {
    let location = location.trim();
    // Fragment, backslash and controls have no place in a redirect
    // target: a fragment would be sent to the server as part of
    // the signed CDN path, and a backslash is a path separator to
    // Windows URL handling but not to the segment checks.
    if location.is_empty()
        || location.contains("..")
        || location.contains(['#', '\\'])
        || location.chars().any(|c| c.is_control())
    {
        return None;
    }
    if let Some(rest) = location.strip_prefix("https://") {
        if !rest.is_empty() && !rest.contains([' ', '\t', '\r', '\n']) {
            return Some(location.to_string());
        }
        return None;
    }
    if location.starts_with("http://") || location.starts_with("//") {
        return None;
    }
    let base = current.strip_prefix("https://")?;
    let host = base.split('/').next()?;
    if host.is_empty() {
        return None;
    }
    if let Some(path) = location.strip_prefix('/') {
        return Some(format!("https://{host}/{path}"));
    }
    let dir = match base.rfind('/') {
        Some(i) => &base[..=i],
        None => base,
    };
    Some(format!("https://{dir}{location}"))
}

#[cfg(windows)]
fn https_get(
    url: &str,
    max_bytes: usize,
    expected_total: u64,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    if !update_url_allowed(url) {
        return Err("update URL host is not allowed".into());
    }
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    unsafe {
        let session = WinHttpOpen(
            wide("AetherMode").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err("update check could not start (WinHTTP)".into());
        }
        WinHttpSetTimeouts(session, 5000, 5000, 10000, 30000);
        let mut current = url.to_string();
        let mut result: Result<Vec<u8>, String> = Err("too many update redirects".into());
        // At most 5 redirect hops: GitHub's release download is one
        // (github.com -> objects.githubusercontent.com). Every hop is
        // re-validated against the host allowlist, so a redirect can
        // never smuggle the installer to a host the release data
        // itself could not name.
        for _hop in 0..=5 {
            if !update_url_allowed(&current) {
                result = Err("update redirect host is not allowed".into());
                break;
            }
            let rest = match current.strip_prefix("https://") {
                Some(r) => r,
                None => {
                    result = Err("only https update URLs are allowed".into());
                    break;
                }
            };
            let (host, path) = match rest.split_once('/') {
                Some((h, p)) => (h, format!("/{p}")),
                None => (rest, "/".to_string()),
            };
            let connect = WinHttpConnect(session, wide(host).as_ptr(), 443, 0);
            if connect.is_null() {
                result = Err("update check could not connect".into());
                break;
            }
            let request = WinHttpOpenRequest(
                connect,
                wide("GET").as_ptr(),
                wide(&path).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            if request.is_null() {
                WinHttpCloseHandle(connect);
                result = Err("update check could not open request".into());
                break;
            }
            // Never follow redirects automatically: the default
            // policy follows any https->https hop, so a 302 from an
            // allowlisted host to anywhere else would be followed
            // without re-checking the host allowlist.
            let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            if WinHttpSetOption(
                request,
                WINHTTP_OPTION_REDIRECT_POLICY,
                &policy as *const u32 as *const std::ffi::c_void,
                4,
            ) == 0
            {
                WinHttpCloseHandle(request);
                WinHttpCloseHandle(connect);
                result = Err("update check could not disable automatic redirects".into());
                break;
            }
            let headers =
                wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
            let sent = WinHttpSendRequest(
                request,
                headers.as_ptr(),
                u32::MAX, // WINHTTP_IGNORE_REQUEST_TOTAL_LENGTH sentinel for headers = -1
                std::ptr::null(),
                0,
                0,
                0,
            );
            let hop_result = (|| -> Result<Result<Vec<u8>, String>, String> {
                if sent == 0 || WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
                    return Err("no answer from GitHub (offline?)".into());
                }
                let mut status: u32 = 0;
                let mut len = 4u32;
                if WinHttpQueryHeaders(
                    request,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    std::ptr::null(),
                    &mut status as *mut u32 as *mut std::ffi::c_void,
                    &mut len,
                    std::ptr::null_mut(),
                ) == 0
                {
                    // A failed status query used to read as
                    // "HTTP 0", hiding the real failure.
                    return Err("GitHub answer could not be read".into());
                }
                if matches!(status, 301 | 302 | 303 | 307 | 308) {
                    // Read the Location header, if any.
                    let mut loc_len = 0u32;
                    WinHttpQueryHeaders(
                        request,
                        WINHTTP_QUERY_LOCATION,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        &mut loc_len,
                        std::ptr::null_mut(),
                    );
                    // Cap before allocating: loc_len comes from
                    // the server, and a huge Location header was
                    // an unbounded allocation. Real signed CDN
                    // URLs are far under 16 KiB.
                    if loc_len > 16 * 1024 {
                        return Err("update redirect refused".into());
                    }
                    let mut buf = vec![0u16; (loc_len as usize / 2).max(1)];
                    let mut got = loc_len;
                    let ok = WinHttpQueryHeaders(
                        request,
                        WINHTTP_QUERY_LOCATION,
                        std::ptr::null(),
                        buf.as_mut_ptr() as *mut std::ffi::c_void,
                        &mut got,
                        std::ptr::null_mut(),
                    );
                    let location = if ok != 0 {
                        let n = (got as usize / 2).saturating_sub(1);
                        String::from_utf16_lossy(&buf[..n.min(buf.len())])
                    } else {
                        String::new()
                    };
                    return Ok(Err(location));
                }
                if status == 404 {
                    return Err("no GitHub release found yet".into());
                }
                if status == 403 || status == 429 {
                    return Err(format!(
                        "GitHub answered HTTP {status} (rate limit or refused); try again later"
                    ));
                }
                if !(200..300).contains(&status) {
                    return Err(format!("GitHub answered HTTP {status}"));
                }
                let mut out = Vec::new();
                let mut buf = [0u8; 16384];
                // Total deadline: per-read timeouts alone let a
                // drip-feed inside 30 s keep the update busy
                // forever. 30 min still fits a 7.5 MB exe on a
                // very slow link.
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30 * 60);
                loop {
                    if std::time::Instant::now() > deadline {
                        return Err("download timed out".into());
                    }
                    let mut read: u32 = 0;
                    if WinHttpReadData(
                        request,
                        buf.as_mut_ptr() as *mut std::ffi::c_void,
                        buf.len() as u32,
                        &mut read,
                    ) == 0
                    {
                        return Err("download interrupted".into());
                    }
                    if read == 0 {
                        break;
                    }
                    out.extend_from_slice(&buf[..read as usize]);
                    // Cap before progress: the UI must never be
                    // told more bytes arrived than the asset has.
                    if out.len() > max_bytes {
                        return Err("download larger than allowed".into());
                    }
                    progress(out.len() as u64, expected_total);
                }
                Ok(Ok(out))
            })();
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connect);
            match hop_result {
                Err(e) => {
                    result = Err(e);
                    break;
                }
                Ok(Ok(bytes)) => {
                    result = Ok(bytes);
                    break;
                }
                Ok(Err(location)) => match resolve_redirect_url(&current, &location) {
                    // Bound hop: asset CDN, the exact API URL, or
                    // this repo's bound asset path only. Another
                    // repo's release on github.com is refused.
                    Some(next) if redirect_allowed(&current, &next) => current = next,
                    _ => {
                        result = Err("update redirect refused".into());
                        break;
                    }
                },
            }
        }
        WinHttpCloseHandle(session);
        result
    }
}

#[cfg(not(windows))]
fn https_get(
    _url: &str,
    _max_bytes: usize,
    _expected_total: u64,
    _progress: &mut dyn FnMut(u64, u64),
) -> Result<Vec<u8>, String> {
    Err("update check runs on Windows only".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(is_newer("0.1.0", "0.1.0-beta"));
        assert!(!is_newer("junk", "0.1.0"));
    }

    #[test]
    fn asset_pick_prefers_exact_exe() {
        let mk = |name: &str| ReleaseAsset {
            name: name.into(),
            url: "https://example.invalid/x".into(),
            size: 1,
            sha256: None,
        };
        let assets = vec![mk("AetherMode.7z"), mk("other.exe"), mk("AetherMode.exe")];
        assert_eq!(pick_asset(&assets).unwrap().name, "AetherMode.exe");
        assert!(pick_asset(&[mk("AetherMode.7z")]).is_none());
        assert!(pick_asset(&[mk("other.exe")]).is_none());
    }

    #[test]
    fn release_json_parses_digest() {
        let text = r#"{"tag_name":"v0.2.0","body":"notes","assets":[
          {"name":"AetherMode.exe","browser_download_url":"https://github.com/iK4w4/AetherMode/releases/download/v0.2.0/AetherMode.exe","size":3,"digest":"sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}]}"#;
        let r = parse_release_json(text).unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(
            r.asset.unwrap().sha256.as_deref(),
            Some(&"a".repeat(64)[..])
        );
    }

    #[test]
    fn release_notes_are_capped_before_render() {
        // 0.3.3 fix: an unbounded release body overflowed the About
        // card. The cap lives in parse_release_json, so prove it here
        // — a regression dropping the take(12000) must fail a test.
        let long_body = "x".repeat(20000);
        let text = format!(r#"{{"tag_name":"v0.3.3","body":"{long_body}","assets":[]}}"#);
        let r = parse_release_json(&text).unwrap();
        assert_eq!(r.notes.chars().count(), 12000);
        assert!(r.notes.chars().all(|c| c == 'x'));
        let short = r#"{"tag_name":"v0.3.3","body":"short notes","assets":[]}"#;
        assert_eq!(parse_release_json(short).unwrap().notes, "short notes");
    }

    #[test]
    fn sha256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn verify_download_accepts_uppercase_digest() {
        let bytes = b"MZ fake exe bytes";
        let asset = ReleaseAsset {
            name: "AetherMode.exe".into(),
            url: "https://github.com/iK4w4/AetherMode/releases/download/v9.9.9/AetherMode.exe"
                .into(),
            size: bytes.len() as u64,
            sha256: Some(sha256_hex(bytes).to_ascii_uppercase()),
        };
        assert!(verify_download(bytes, &asset).is_ok());
    }

    #[test]
    fn download_needs_digest_and_github_host() {
        let bytes = b"MZ-new";
        let no_digest = ReleaseAsset {
            name: "AetherMode.exe".into(),
            url: "https://github.com/x".into(),
            size: bytes.len() as u64,
            sha256: None,
        };
        assert!(verify_download(bytes, &no_digest).is_err());
        let with_digest = ReleaseAsset {
            sha256: Some(sha256_hex(bytes)),
            ..no_digest.clone()
        };
        assert!(verify_download(bytes, &with_digest).is_ok());
        assert!(update_url_allowed("https://github.com/iK4w4/AetherMode/x"));
        assert!(update_url_allowed(
            "https://release-assets.githubusercontent.com/x"
        ));
        assert!(!update_url_allowed("https://example.invalid/x"));
        assert!(!update_url_allowed("https://github.com@example.invalid/x"));
        assert!(!update_url_allowed("http://github.com/x"));
    }

    #[test]
    fn asset_url_is_bound_to_this_repo_release_and_tag() {
        let good = "https://github.com/iK4w4/AetherMode/releases/download/v0.3.5/AetherMode.exe";
        assert!(release_asset_url_allowed(good, "v0.3.5"));
        assert!(asset_url_for_version(good, "0.3.5"));
        // Another repo, another tag, another file, encoded or
        // query-smuggled paths: all refused however real the host.
        for bad in [
            "https://github.com/evil/AetherMode/releases/download/v0.3.5/AetherMode.exe",
            "https://github.com/iK4w4/Other/releases/download/v0.3.5/AetherMode.exe",
            "https://github.com/iK4w4/AetherMode/releases/download/v9.9.9/AetherMode.exe",
            "https://github.com/iK4w4/AetherMode/releases/download/v0.3.5/other.exe",
            "https://github.com/iK4w4/AetherMode/releases/download/v0.3.5/AetherMode.exe?x=1",
            "https://github.com/iK4w4/AetherMode/releases/download/v0.3.5%2f..%2fAetherMode.exe",
            "https://objects.githubusercontent.com/abc/AetherMode.exe",
            "https://github.com@evil.invalid/iK4w4/AetherMode/releases/download/v0.3.5/AetherMode.exe",
        ] {
            assert!(!release_asset_url_allowed(bad, "v0.3.5"), "{bad}");
            assert!(!asset_url_for_version(bad, "0.3.5"), "{bad}");
        }
        // Crafted release JSON: the foreign asset is dropped and
        // the foreign page falls back to the releases index,
        // while the version still parses.
        let text = r#"{"tag_name":"v0.3.5","body":"notes","html_url":"https://github.com/evil/AetherMode/releases/tag/v0.3.5","assets":[
          {"name":"AetherMode.exe","browser_download_url":"https://github.com/evil/AetherMode/releases/download/v0.3.5/AetherMode.exe","size":3,"digest":"sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}]}"#;
        let r = parse_release_json(text).unwrap();
        assert!(r.asset.is_none());
        assert_eq!(r.html_url, RELEASES_PAGE);
        // This repo's own page for the tag is kept.
        let text = r#"{"tag_name":"v0.3.5","body":"notes","html_url":"https://github.com/iK4w4/AetherMode/releases/tag/v0.3.5","assets":[]}"#;
        assert_eq!(
            parse_release_json(text).unwrap().html_url,
            "https://github.com/iK4w4/AetherMode/releases/tag/v0.3.5"
        );
    }

    #[test]
    fn redirect_hops_stay_bound_to_this_repo_or_cdn() {
        let current = "https://github.com/iK4w4/AetherMode/releases/download/v0.3.5/AetherMode.exe";
        assert!(redirect_allowed(
            current,
            "https://objects.githubusercontent.com/abc/AetherMode.exe?sig=1"
        ));
        assert!(redirect_allowed(
            current,
            "https://release-assets.githubusercontent.com/abc"
        ));
        assert!(redirect_allowed(current, current));
        // Another repo's release, or any other github.com path.
        assert!(!redirect_allowed(
            current,
            "https://github.com/evil/AetherMode/releases/download/v0.3.5/AetherMode.exe"
        ));
        assert!(!redirect_allowed(
            current,
            "https://github.com/iK4w4/AetherMode/releases"
        ));
        assert!(!redirect_allowed(current, "https://example.invalid/x"));
        assert!(redirect_allowed(RELEASES_API, RELEASES_API));
        assert!(!redirect_allowed(
            RELEASES_API,
            "https://api.github.com/repos/evil/AetherMode/releases/latest"
        ));
    }

    #[test]
    fn rollback_backup_state_distinguishes_unknown_from_absent() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-backup-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert_eq!(rollback_backup_state(&exe), RollbackBackup::Absent);
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        // .old with no marker: not ours, provably absent as a backup.
        assert_eq!(rollback_backup_state(&exe), RollbackBackup::Absent);
        // Marker exists but unreadable as text (a directory): unknown,
        // never treated as proof there is nothing to roll back to.
        std::fs::create_dir_all(old_marker_path(&exe)).unwrap();
        assert_eq!(rollback_backup_state(&exe), RollbackBackup::Unknown);
        std::fs::remove_dir_all(old_marker_path(&exe)).unwrap();
        std::fs::write(old_marker_path(&exe), "aethermode update").unwrap();
        assert_eq!(rollback_backup_state(&exe), RollbackBackup::Ours);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_install_removes_staged_file() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-stage-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let stage = dir.join("AetherMode-update");
        std::fs::create_dir_all(&stage).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-old").unwrap();
        // Unmarked .old blocks replace_exe: staged file and its
        // folder must not be left behind.
        std::fs::write(old_exe_path(&exe), b"user copy").unwrap();
        let staged = stage.join("AetherMode-new-1-0.exe");
        std::fs::write(&staged, b"MZ-new").unwrap();
        assert!(install_staged_update(&exe, &staged, &stage, "0.3.5").is_err());
        assert!(!staged.exists());
        assert!(!stage.exists());
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        // The pre-swap marker does not survive a failed install:
        // it must not count launches against the original exe.
        assert!(!pending_marker_path(&exe).exists());
        // Success path installs and writes the pending marker.
        std::fs::remove_file(old_exe_path(&exe)).unwrap();
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(&staged, b"MZ-new").unwrap();
        assert_eq!(
            install_staged_update(&exe, &staged, &stage, "0.3.5").unwrap(),
            exe
        );
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-new");
        assert!(pending_marker_path(&exe).exists());
        assert!(!stage.exists());
        // Marker path blocked: install aborts before the swap, so
        // the exe is untouched and a retry is safe.
        std::fs::remove_file(pending_marker_path(&exe)).unwrap();
        std::fs::create_dir(pending_marker_path(&exe)).unwrap();
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(&staged, b"MZ-newer").unwrap();
        assert!(install_staged_update(&exe, &staged, &stage, "0.3.6").is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn attempt_marker_write_failure_is_returned_not_swallowed() {
        let dir = std::env::temp_dir().join(format!("aethermode-attempt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-new").unwrap();
        // Marker path blocked by a directory: the write fails and
        // the caller (update_launch_attempt) logs + rolls back
        // instead of silently retrying forever.
        std::fs::create_dir(pending_marker_path(&exe)).unwrap();
        assert!(write_attempt_marker(&exe, "0.3.5", 1).is_err());
        std::fs::remove_dir(pending_marker_path(&exe)).unwrap();
        write_attempt_marker(&exe, "0.3.5", 2).unwrap();
        assert_eq!(read_pending_marker(&exe), Some(("0.3.5".into(), 2, false)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn redirect_resolves_github_cdn_and_refuses_the_rest() {
        let current = "https://github.com/iK4w4/AetherMode/releases/download/v0.3.3/AetherMode.exe";
        // The real GitHub hop: github.com -> objects.githubusercontent.com.
        assert_eq!(
            resolve_redirect_url(
                current,
                "https://objects.githubusercontent.com/abc/AetherMode.exe"
            )
            .as_deref(),
            Some("https://objects.githubusercontent.com/abc/AetherMode.exe")
        );
        // Absolute and relative paths stay on the same host.
        assert_eq!(
            resolve_redirect_url(current, "/other/AetherMode.exe").as_deref(),
            Some("https://github.com/other/AetherMode.exe")
        );
        assert_eq!(
            resolve_redirect_url(current, "AetherMode.exe").as_deref(),
            Some("https://github.com/iK4w4/AetherMode/releases/download/v0.3.3/AetherMode.exe")
        );
        // Downgrades, scheme-relative, escapes and empties are refused.
        assert!(resolve_redirect_url(current, "http://github.com/x").is_none());
        assert!(resolve_redirect_url(current, "//evil.invalid/x").is_none());
        assert!(resolve_redirect_url(current, "../x").is_none());
        assert!(resolve_redirect_url(current, "").is_none());
        assert!(resolve_redirect_url(current, "   ").is_none());
    }

    #[test]
    fn notes_render_without_raw_markdown() {
        let notes = "## What's different since 0.2.0\n\n### Added\n\n- **152 settings** — each with a reason,\n  wrapped onto a second line.\n- See [Releases](https://github.com/x) and `code` and *plain*.\n\n### Fixed\n\n- **GPU counted** — in game.\n";
        let blocks = parse_notes(notes);
        assert_eq!(
            blocks[0],
            NoteBlock::Heading("What's different since 0.2.0".into())
        );
        assert_eq!(blocks[1], NoteBlock::Section("Added".into()));
        let NoteBlock::Bullet(spans) = &blocks[2] else {
            panic!("bullet")
        };
        assert_eq!(spans[0].text, "152 settings");
        assert!(spans[0].bold);
        let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert!(joined.contains("wrapped onto a second line"), "{joined}");
        assert!(!joined.contains("**"));
        let NoteBlock::Bullet(spans) = &blocks[3] else {
            panic!("bullet")
        };
        let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, "See Releases and code and plain.");
        assert!(spans.iter().any(|s| s.code && s.text == "code"));
        assert_eq!(blocks[4], NoteBlock::Section("Fixed".into()));
        // No block anywhere carries visible markup.
        for block in &blocks {
            let text = format!("{block:?}");
            assert!(!text.contains("##") && !text.contains("**"), "{text}");
        }
    }

    #[test]
    fn multiword_italic_strips_snake_case_stays() {
        let joined = |s: &str| {
            parse_note_spans(s)
                .into_iter()
                .map(|sp| sp.text)
                .collect::<String>()
        };
        // Multi-word italic degrades to plain text, no asterisks.
        assert_eq!(joined("a *two words* here"), "a two words here");
        assert_eq!(joined("a _two words_ here"), "a two words here");
        // Single-word italic still strips.
        assert_eq!(joined("a *plain* here"), "a plain here");
        // Marks inside words / math stay literal.
        assert_eq!(joined("snake_case_name"), "snake_case_name");
        assert_eq!(joined("2*3*4"), "2*3*4");
        assert_eq!(joined("2 * 3 * 4"), "2 * 3 * 4");
        // Unclosed or space-flanked marks stay literal.
        assert_eq!(joined("a *never closed"), "a *never closed");
        assert_eq!(joined("a * not italic * b"), "a * not italic * b");
    }

    #[test]
    fn notes_unclosed_brackets_stay_literal_and_links_still_parse() {
        let joined = |s: &str| {
            parse_note_spans(s)
                .into_iter()
                .map(|sp| sp.text)
                .collect::<String>()
        };
        // Unclosed link openers are literal text, however many: the
        // dead-link shortcut must not eat or alter them.
        assert_eq!(joined(&"[x".repeat(6000)), "[x".repeat(6000));
        assert_eq!(joined(&"[a](".repeat(3000)), "[a](".repeat(3000));
        // A real link before the unclosed tail still parses.
        assert_eq!(joined("[a](https://x) [b [c"), "a [b [c");
        // Existing greedy shape kept: the first "](" wins.
        assert_eq!(joined("[b [a](https://x)"), "b [a");
    }

    #[test]
    fn notes_and_version_parsers_never_panic_on_token_soup() {
        // Deterministic fuzz-ish probe: seeded token soup through
        // every notes/version entry point.
        let tokens = [
            "[",
            "]",
            "(",
            ")",
            "*",
            "**",
            "`",
            "_",
            "- ",
            "# ",
            "1. ",
            "> ",
            "[ ] ",
            "<!--",
            "v",
            "V",
            ".",
            "-",
            "+",
            "alpha",
            "1",
            "999999999999",
            "\u{202e}",
            "\u{feff}",
            "é",
            "\u{0}",
            "a b",
            "snake_case",
        ];
        let mut state = 0x0123_4567_89ab_cdef_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..4000 {
            let mut text = String::new();
            for _ in 0..(next() % 40) {
                text.push_str(tokens[(next() as usize) % tokens.len()]);
            }
            let _ = parse_notes(&text);
            let _ = parse_note_spans(&text);
            let _ = parse_version(&text);
            let _ = version_cmp(&text, "0.3.5");
            let _ = parse_release_json(&text);
        }
    }

    #[test]
    fn banner_asks_once_per_version_badge_stays() {
        // New version, checks on: banner.
        assert!(update_banner_visible(Some("0.3.1"), "", true, false));
        // Dismissed that version: no banner, badge stays.
        assert!(!update_banner_visible(Some("0.3.1"), "0.3.1", true, false));
        assert!(update_badge_visible(Some("0.3.1")));
        // Newer than dismissed: banner again.
        assert!(update_banner_visible(Some("0.3.2"), "0.3.1", true, false));
        // Dismissed a newer version, feed serves an older one (yanked
        // release / stale cache): no banner for a downgrade, manual
        // check included — the user already said Later to newer.
        assert!(!update_banner_visible(Some("0.3.3"), "0.3.4", true, false));
        assert!(!update_banner_visible(Some("0.3.3"), "0.3.4", false, true));
        // A pre-release sorts before the plain release it was cut
        // from, so it never re-banners after the plain one was
        // dismissed — and the plain release still banners after its
        // pre-release was dismissed.
        assert!(!update_banner_visible(
            Some("0.3.1-beta"),
            "0.3.1",
            true,
            false
        ));
        assert!(update_banner_visible(
            Some("0.3.1"),
            "0.3.1-beta",
            true,
            false
        ));
        // Unparseable tags fall back to string comparison: a real
        // update is never silenced by a weird tag.
        assert!(update_banner_visible(Some("nightly"), "0.3.1", true, false));
        assert!(!update_banner_visible(
            Some("nightly"),
            "nightly",
            true,
            false
        ));
        // Checks off: no nag; manual find still answers.
        assert!(!update_banner_visible(Some("0.3.1"), "", false, false));
        assert!(update_banner_visible(Some("0.3.1"), "", false, true));
        assert!(!update_banner_visible(None, "", true, true));
        assert!(!update_badge_visible(None));
    }

    #[test]
    fn pending_update_rolls_back_after_failed_starts() {
        let dir = std::env::temp_dir().join(format!("aethermode-pend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        write_pending_marker(&exe, "0.3.1").unwrap();
        // Launches that never confirm: first MAX attempts pass.
        for _ in 0..MAX_UPDATE_ATTEMPTS {
            assert!(!update_launch_attempt(&exe));
        }
        // Next launch rolls back: old exe restored, new kept aside.
        assert!(update_launch_attempt(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        assert_eq!(
            std::fs::read(dir.join("AetherMode.exe.failed")).unwrap(),
            b"MZ-new"
        );
        assert!(!pending_marker_path(&exe).exists());
        // No marker: ordinary launch, nothing touched.
        assert!(!update_launch_attempt(&exe));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn maxed_attempt_counter_still_rolls_back() {
        // The counter comes from a marker file, so it can hold
        // u32::MAX (garbled write, planted file). A plain `+ 1`
        // panics in debug and wraps to 0 in release, resetting the
        // counter so a broken update retries forever instead of
        // rolling back after 3 failed starts.
        let dir = std::env::temp_dir().join(format!("aethermode-max-pend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        std::fs::write(
            pending_marker_path(&exe),
            format!("aethermode update pending\n0.3.3\n{}\n", u32::MAX),
        )
        .unwrap();
        assert!(update_launch_attempt(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        assert_eq!(
            std::fs::read(dir.join("AetherMode.exe.failed")).unwrap(),
            b"MZ-new"
        );
        assert!(!pending_marker_path(&exe).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_marker_publishes_atomically() {
        // The old truncate-then-write left truncated markers on a
        // power cut (run 21 recovered them); the new write must
        // publish whole or not at all, and a shorter rewrite must
        // leave no residue of the longer previous content.
        let dir =
            std::env::temp_dir().join(format!("aethermode-write-marker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("AetherMode.exe.update-pending");
        write_marker(&marker, "aethermode update pending\n0.3.3\n0\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap(),
            "aethermode update pending\n0.3.3\n0\n"
        );
        write_marker(&marker, "short\n").unwrap();
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "short\n");
        assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".tmp-")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn write_marker_never_follows_a_planted_symlink() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-marker-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("victim.txt");
        std::fs::write(&target, b"do not touch").unwrap();
        let marker = dir.join("AetherMode.exe.update-pending");
        std::os::unix::fs::symlink(&target, &marker).unwrap();
        write_marker(&marker, "aethermode update pending\n0.3.3\n0\n").unwrap();
        assert!(!std::fs::symlink_metadata(&marker)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap(),
            "aethermode update pending\n0.3.3\n0\n"
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"do not touch");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_pending_marker_still_rolls_back() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-corrupt-pend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        // Truncated marker (cut mid-write: no attempts line) with a
        // valid previous exe: still rolls back, never silently
        // disables the safety net.
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        std::fs::write(
            pending_marker_path(&exe),
            b"aethermode update pending\n0.3.1\n",
        )
        .unwrap();
        assert!(update_launch_attempt(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        assert_eq!(
            std::fs::read(dir.join("AetherMode.exe.failed")).unwrap(),
            b"MZ-new"
        );
        assert!(!pending_marker_path(&exe).exists());
        // Garbled attempts with nothing to roll back to: the stale
        // marker is cleared instead of lingering forever.
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(
            pending_marker_path(&exe),
            b"aethermode update pending\n0.3.1\nxx\n",
        )
        .unwrap();
        assert!(!update_launch_attempt(&exe));
        assert!(!pending_marker_path(&exe).exists());
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-new");
        // A foreign marker is never ours: untouched, no rollback.
        std::fs::write(pending_marker_path(&exe), b"someone else\n1\n").unwrap();
        assert!(!update_launch_attempt(&exe));
        assert!(pending_marker_path(&exe).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_and_rollback() {
        let dir = std::env::temp_dir().join(format!("aethermode-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        let new = dir.join("new.exe");
        std::fs::write(&exe, b"MZ-old").unwrap();
        std::fs::write(&new, b"MZ-new").unwrap();
        replace_exe(&exe, &new).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-new");
        assert_eq!(std::fs::read(old_exe_path(&exe)).unwrap(), b"MZ-old");
        // Missing staged file: original must come back, typed
        // intact so the caller may clear the rollback marker.
        let err = replace_exe(&exe, &dir.join("missing.exe")).unwrap_err();
        assert!(err.exe_intact(), "{err}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_exe_restore_failure_is_typed_not_intact() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-upd-restore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-old").unwrap();
        // Missing staged file forces the restore step; the
        // injected restore fails, stranding the original at .old.
        let err = replace_exe_with_restore(&exe, &dir.join("missing.exe"), |_, _| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "injected restore failure",
            ))
        })
        .unwrap_err();
        assert!(!err.exe_intact(), "{err}");
        assert!(matches!(err, ReplaceExeError::RestoreFailed(_)));
        assert!(err.message().contains("rename it back"), "{err}");
        assert!(!exe.exists());
        assert_eq!(std::fs::read(old_exe_path(&exe)).unwrap(), b"MZ-old");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_stale_staged_updates_keeps_live_and_removes_dead() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-stale-stage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        let stage = dir.join("AetherMode-update");
        std::fs::create_dir_all(&stage).unwrap();
        let dead = stage.join("AetherMode-new-999999-0.exe");
        let live = stage.join(format!("AetherMode-new-{}-0.exe", std::process::id()));
        let fresh = stage.join("AetherMode-new-999998-0.exe");
        let malformed = stage.join("AetherMode-new-abc-0.exe");
        let foreign = stage.join("notes.txt");
        std::fs::write(&dead, b"MZ-dead").unwrap();
        std::fs::write(&live, b"MZ-live").unwrap();
        std::fs::write(&fresh, b"MZ-fresh").unwrap();
        std::fs::write(&malformed, b"MZ-malformed").unwrap();
        std::fs::write(&foreign, b"keep me").unwrap();
        let hour = std::time::Duration::from_secs(STAGED_UPDATE_MIN_AGE_SECS);
        // Fresh sweep: nothing is old enough to remove.
        cleanup_stale_staged_updates_at(&exe, std::time::SystemTime::now(), hour);
        assert!(dead.exists());
        assert!(live.exists());
        assert!(fresh.exists());
        // Two hours later: the dead file goes; our own pid, the
        // malformed name and the foreign file stay. The fresh file
        // is the same age as the dead one, so it goes too.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2 * 3600);
        cleanup_stale_staged_updates_at(&exe, later, hour);
        assert!(!dead.exists());
        assert!(!fresh.exists());
        assert!(live.exists());
        assert!(malformed.exists());
        assert!(foreign.exists());
        assert!(stage.exists());
        // A file written just now is fresh at a near `now`, even
        // though an older sweep already ran.
        std::fs::write(&fresh, b"MZ-fresh").unwrap();
        let soon = std::time::SystemTime::now() + std::time::Duration::from_secs(30 * 60);
        cleanup_stale_staged_updates_at(&exe, soon, hour);
        assert!(fresh.exists());
        assert!(stage.exists());
        // Hours later the fresh file goes too, but the folder stays
        // while our own pid's file and the malformed name remain.
        std::fs::remove_file(&foreign).unwrap();
        cleanup_stale_staged_updates_at(
            &exe,
            soon + std::time::Duration::from_secs(2 * 3600),
            hour,
        );
        assert!(!fresh.exists());
        assert!(live.exists());
        assert!(malformed.exists());
        assert!(stage.exists());
        let _ = std::fs::remove_dir_all(&dir);
        // A folder holding only a dead staged file is removed whole.
        let dir2 = std::env::temp_dir().join(format!(
            "aethermode-stale-stage-empty-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir2);
        let stage2 = dir2.join("AetherMode-update");
        std::fs::create_dir_all(&stage2).unwrap();
        std::fs::write(stage2.join("AetherMode-new-999999-0.exe"), b"MZ-dead").unwrap();
        cleanup_stale_staged_updates_at(
            &dir2.join("AetherMode.exe"),
            std::time::SystemTime::now() + std::time::Duration::from_secs(2 * 3600),
            hour,
        );
        assert!(!stage2.exists());
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn release_without_exe_asset_still_parses() {
        // Up to date (or newer) with no exe attached: the check
        // answers with the version instead of failing outright.
        let text = r#"{"tag_name":"v0.3.1","body":"notes","assets":[]}"#;
        let r = parse_release_json(text).unwrap();
        assert_eq!(r.version, "0.3.1");
        assert!(r.asset.is_none());
        assert!(!is_newer(&r.version, "0.3.1"));
    }

    #[test]
    fn unmarked_old_and_failed_files_are_never_deleted() {
        let dir = std::env::temp_dir().join(format!("aethermode-unmarked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        let new = dir.join("new.exe");
        std::fs::write(&exe, b"MZ-old").unwrap();
        std::fs::write(&new, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"user copy").unwrap();
        // Unmarked .old blocks the install and survives untouched.
        assert!(replace_exe(&exe, &new).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        assert_eq!(std::fs::read(old_exe_path(&exe)).unwrap(), b"user copy");
        // Unmarked .old is never rolled back over the exe either.
        assert!(!rollback_to_old(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        assert_eq!(std::fs::read(old_exe_path(&exe)).unwrap(), b"user copy");
        // Marked .old rolls back, keeping an existing .failed.
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        std::fs::write(dir.join("AetherMode.exe.failed"), b"user failed").unwrap();
        assert!(rollback_to_old(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"user copy");
        assert_eq!(
            std::fs::read(dir.join("AetherMode.exe.failed")).unwrap(),
            b"user failed"
        );
        assert_eq!(
            std::fs::read(dir.join("AetherMode.exe.failed2")).unwrap(),
            b"MZ-old"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rollback_never_overwrites_when_all_failed_slots_taken() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-failed-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        // Fill every numbered .failed slot with sentinel content.
        for n in 1..1000 {
            let name = if n == 1 {
                "AetherMode.exe.failed".to_string()
            } else {
                format!("AetherMode.exe.failed{n}")
            };
            std::fs::write(dir.join(name), b"sentinel").unwrap();
        }
        assert!(rollback_to_old(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        // No numbered slot was overwritten, and the failed exe
        // landed under a fresh pid+timestamp name.
        let mut kept = false;
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("AetherMode.exe.failed-") {
                assert_eq!(std::fs::read(entry.path()).unwrap(), b"MZ-new");
                kept = true;
            } else if name.starts_with("AetherMode.exe.failed") {
                assert_eq!(std::fs::read(entry.path()).unwrap(), b"sentinel");
            }
        }
        assert!(kept);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn confirmed_marker_never_rolls_back_and_bom_is_tolerated() {
        let dir = std::env::temp_dir().join(format!("aethermode-confirmed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        // BOM + attempts past the limit, but confirmed: no rollback.
        std::fs::write(
            pending_marker_path(&exe),
            "\u{feff}aethermode update pending\n0.3.1\n9\nconfirmed\n",
        )
        .unwrap();
        assert!(!update_launch_attempt(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-new");
        // Cleanup keeps the marker when the old exe cannot go:
        // a directory at the .old path cannot be removed as a file.
        std::fs::remove_file(old_exe_path(&exe)).unwrap();
        std::fs::create_dir(old_exe_path(&exe)).unwrap();
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        cleanup_old_exe_at(&exe);
        assert!(old_marker_path(&exe).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn version_order_is_semver_not_bool() {
        // Pre-release identifiers order among themselves.
        assert!(is_newer("0.3.6-beta", "0.3.6-alpha"));
        assert!(is_newer("0.3.6-alpha.1", "0.3.6-alpha"));
        assert!(is_newer("0.3.6-alpha.beta", "0.3.6-alpha.1"));
        assert!(is_newer("0.3.6-beta.11", "0.3.6-beta.2"));
        assert!(is_newer("0.3.6", "0.3.6-rc.1"));
        // Build metadata is ignored, not a parse failure.
        assert_eq!(version_cmp("0.3.6+build5", "0.3.6"), Some(Ordering::Equal));
        assert!(is_newer("v0.3.7+build", "0.3.6"));
        // Malformed tags never parse: double v, empty pre-release,
        // empty build, huge core, overflowing component.
        for bad in [
            "vv0.3.6",
            "0.3.6-",
            "0.3.6+",
            "0.3.6-alpha..1",
            "1.2.3.4.5.6.7",
            "9999999999.0.0",
            "0.3.6-alpha_beta",
        ] {
            assert!(parse_version(bad).is_none(), "{bad}");
            assert!(!is_newer(bad, "0.3.5"), "{bad}");
        }
    }

    #[test]
    fn release_json_rejects_prerelease_and_padded_tag() {
        let pre = r#"{"tag_name":"v9.9.9","prerelease":true,"body":"x","assets":[]}"#;
        assert!(parse_release_json(pre).is_err());
        let padded = r#"{"tag_name":" v9.9.9 ","body":"x","assets":[]}"#;
        assert!(parse_release_json(padded).is_err());
        let double_v = r#"{"tag_name":"vv9.9.9","body":"x","assets":[]}"#;
        assert!(parse_release_json(double_v).is_err());
        // Bidi/control spoofing in notes is stripped before render.
        let spoof = "{\"tag_name\":\"v9.9.9\",\"body\":\"safe\\u202eevil\\u0007\",\"assets\":[]}";
        let r = parse_release_json(spoof).unwrap();
        assert_eq!(r.notes, "safeevil");
        // A cap landing mid-line backs up to the last newline, so
        // no sliced ** marker is left on screen.
        let body = format!("{}\n**{}", "x".repeat(11990), "y".repeat(100));
        let text = format!(r#"{{"tag_name":"v9.9.9","body":{body:?},"assets":[]}}"#);
        let r = parse_release_json(&text).unwrap();
        assert_eq!(r.notes.chars().count(), 11990);
        assert!(!r.notes.contains("**"));
    }

    #[test]
    fn pick_asset_skips_unusable_duplicate() {
        let mk = |name: &str, size: u64, sha: Option<String>| ReleaseAsset {
            name: name.into(),
            url: "https://github.com/iK4w4/AetherMode/releases/download/v9.9.9/AetherMode.exe"
                .into(),
            size,
            sha256: sha,
        };
        let assets = vec![
            mk("AETHERMODE.EXE", 0, None),
            mk("AetherMode.exe", 10, Some("a".repeat(64))),
        ];
        let picked = pick_asset(&assets).unwrap();
        assert_eq!(picked.size, 10);
        assert!(picked.sha256.is_some());
    }

    #[test]
    fn redirect_is_bound_to_origin_and_tag() {
        let asset = "https://github.com/iK4w4/AetherMode/releases/download/v0.3.6/AetherMode.exe";
        // API check cannot wander to the CDN or github.com.
        assert!(!redirect_allowed(
            RELEASES_API,
            "https://objects.githubusercontent.com/abc"
        ));
        assert!(!redirect_allowed(RELEASES_API, asset));
        // Asset download cannot wander to the API.
        assert!(!redirect_allowed(asset, RELEASES_API));
        // Same repo, different tag: refused from a bound asset URL.
        assert!(!redirect_allowed(
            asset,
            "https://github.com/iK4w4/AetherMode/releases/download/v9.9.9/AetherMode.exe"
        ));
        assert!(redirect_allowed(asset, asset));
        assert!(redirect_allowed(
            asset,
            "https://release-assets.githubusercontent.com/abc?sig=1"
        ));
        // Fragment / backslash / control in a Location: refused.
        for bad in [
            "https://objects.githubusercontent.com/a#frag",
            "https://objects.githubusercontent.com\\@evil.invalid/",
            "/iK4w4/AetherMode/releases/download/v0.3.6/AetherMode.exe#x",
        ] {
            assert!(resolve_redirect_url(asset, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn notes_blank_line_separates_and_lists_parse() {
        let notes = "### Added\n\n- first bullet\n  wrapped\n\nA separate paragraph.\n\n#### Details\n\n1. one\n2. two\n- [ ] todo item\n> quoted line\n";
        let blocks = parse_notes(notes);
        assert_eq!(blocks[0], NoteBlock::Section("Added".into()));
        let NoteBlock::Bullet(spans) = &blocks[1] else {
            panic!("bullet")
        };
        let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, "first bullet wrapped");
        // Paragraph after a blank line is its own block, not glued
        // onto the bullet above.
        let NoteBlock::Para(spans) = &blocks[2] else {
            panic!("para, got {:?}", blocks[2])
        };
        let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, "A separate paragraph.");
        assert_eq!(blocks[3], NoteBlock::Section("Details".into()));
        for (i, want) in [(4, "one"), (5, "two"), (6, "todo item")] {
            let NoteBlock::Bullet(spans) = &blocks[i] else {
                panic!("bullet {i}: {:?}", blocks[i])
            };
            let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(joined, want);
        }
        let NoteBlock::Para(spans) = &blocks[7] else {
            panic!("quote para")
        };
        let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, "quoted line");
    }

    #[test]
    fn sha256_padding_boundaries() {
        // Known vectors at every padding edge (55/56/63/64/65,
        // 119/120/127/128) plus a multi-block input.
        for (n, want) in [
            (
                55,
                "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318",
            ),
            (
                56,
                "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a",
            ),
            (
                63,
                "7d3e74a05d7db15bce4ad9ec0658ea98e3f06eeecf16b4c6fff2da457ddc2f34",
            ),
            (
                64,
                "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb",
            ),
            (
                65,
                "635361c48bb9eab14198e76ea8ab7f1a41685d6ad62aa9146d301d4f17eb0ae0",
            ),
            (
                119,
                "31eba51c313a5c08226adf18d4a359cfdfd8d2e816b13f4af952f7ea6584dcfb",
            ),
            (
                120,
                "2f3d335432c70b580af0e8e1b3674a7c020d683aa5f73aaaedfdc55af904c21c",
            ),
            (
                128,
                "6836cf13bac400e9105071cd6af47084dfacad4e5e302c94bfed24e013afb73e",
            ),
            (
                1000,
                "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3",
            ),
        ] {
            assert_eq!(sha256_hex(&vec![b'a'; n]), want, "len {n}");
        }
    }

    #[test]
    fn oversized_or_garbled_pending_marker_still_rolls_back() {
        let dir = std::env::temp_dir().join(format!("aethermode-big-pend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        // Our first line, then padding past the 1024 read cap:
        // still ours, still rolls back.
        let mut marker = b"aethermode update pending\n0.3.6\n0\n".to_vec();
        marker.extend(vec![b'x'; 4096]);
        std::fs::write(pending_marker_path(&exe), &marker).unwrap();
        assert!(update_launch_attempt(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        // Garbled version line routes through corrupt rollback too.
        std::fs::write(&exe, b"MZ-new").unwrap();
        std::fs::write(old_exe_path(&exe), b"MZ-old").unwrap();
        std::fs::write(old_marker_path(&exe), b"aethermode update").unwrap();
        std::fs::write(
            pending_marker_path(&exe),
            b"aethermode update pending\nnot-a-version\n0\n",
        )
        .unwrap();
        assert!(update_launch_attempt(&exe));
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-old");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_small_text_cap_never_overflows() {
        let dir = std::env::temp_dir().join(format!("aethermode-small-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("marker");
        std::fs::write(&file, b"hello").unwrap();
        assert_eq!(read_small_text(&file, usize::MAX).as_deref(), Some("hello"));
        assert_eq!(read_small_text(&file, 5).as_deref(), Some("hello"));
        assert!(read_small_text(&file, 4).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(unix)]
    fn stale_sweep_never_follows_staging_symlink_and_clears_marker_temps() {
        let dir =
            std::env::temp_dir().join(format!("aethermode-sweep-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("AetherMode.exe");
        // Staging folder is a symlink to a folder holding an aged
        // staged-pattern file: the sweep must not delete through it.
        let elsewhere = dir.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let victim = elsewhere.join("AetherMode-new-999999-0.exe");
        std::fs::write(&victim, b"keep").unwrap();
        std::os::unix::fs::symlink(&elsewhere, dir.join("AetherMode-update")).unwrap();
        // Aged marker temp from a dead pid goes; our own pid's stays.
        let dead_tmp = dir.join("AetherMode.exe.update-pending.tmp-999999-0");
        let own_tmp = dir.join(format!(
            "AetherMode.exe.old.marker.tmp-{}-0",
            std::process::id()
        ));
        std::fs::write(&dead_tmp, b"x").unwrap();
        std::fs::write(&own_tmp, b"x").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2 * 3600);
        cleanup_stale_staged_updates_at(
            &exe,
            later,
            std::time::Duration::from_secs(STAGED_UPDATE_MIN_AGE_SECS),
        );
        assert!(victim.exists());
        assert!(!dead_tmp.exists());
        assert!(own_tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn installer_refuses_not_newer_and_bad_digest_before_download() {
        // Same/older version and a non-hex digest are refused from
        // the release data alone — no network is touched, which is
        // what makes this testable off Windows.
        let mk = |version: &str, sha: &str| {
            Release {
            version: version.into(),
            notes: String::new(),
            html_url: RELEASES_PAGE.into(),
            asset: Some(ReleaseAsset {
                name: "AetherMode.exe".into(),
                url: format!(
                    "https://github.com/iK4w4/AetherMode/releases/download/v{version}/AetherMode.exe"
                ),
                size: 1024,
                sha256: Some(sha.into()),
            }),
        }
        };
        let err = download_and_install_progress(
            &mk(crate::core::APP_VERSION, &"a".repeat(64)),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(err.contains("not newer"), "{err}");
        let err =
            download_and_install_progress(&mk("99.0.0", &"z".repeat(64)), &mut |_| {}).unwrap_err();
        assert!(err.contains("SHA-256"), "{err}");
    }
}
