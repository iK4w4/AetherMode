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
    pub asset: ReleaseAsset,
}

/// Parse "v1.2.3" / "1.2" / "1.2.3-beta" into comparable parts.
/// A pre-release suffix sorts before the plain release.
pub fn parse_version(s: &str) -> Option<(Vec<u64>, bool)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match s.split_once('-') {
        Some((c, _)) => (c, true),
        None => (s, false),
    };
    let mut parts = Vec::new();
    for p in core.split('.') {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        parts.push(p.parse::<u64>().ok()?);
    }
    if parts.is_empty() {
        return None;
    }
    Some((parts, pre))
}

pub fn version_cmp(a: &str, b: &str) -> Option<Ordering> {
    let (mut pa, prea) = parse_version(a)?;
    let (mut pb, preb) = parse_version(b)?;
    let n = pa.len().max(pb.len());
    pa.resize(n, 0);
    pb.resize(n, 0);
    Some(match pa.cmp(&pb) {
        Ordering::Equal => match (prea, preb) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => Ordering::Equal,
        },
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
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("AetherMode.exe"))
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

pub fn parse_release_json(text: &str) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("release data unreadable: {e}"))?;
    if v.get("draft").and_then(|d| d.as_bool()) == Some(true) {
        return Err("latest release is a draft".into());
    }
    let tag = v
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or("release has no version tag")?;
    if parse_version(tag).is_none() {
        return Err(format!("release tag '{tag}' is not a version"));
    }
    let notes = v
        .get("body")
        .and_then(|b| b.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(4000)
        .collect::<String>();
    let mut assets = Vec::new();
    if let Some(list) = v.get("assets").and_then(|a| a.as_array()) {
        for a in list {
            let (Some(name), Some(url)) = (
                a.get("name").and_then(|n| n.as_str()),
                a.get("browser_download_url").and_then(|u| u.as_str()),
            ) else {
                continue;
            };
            if !update_url_allowed(url) {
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
    let asset = pick_asset(&assets)
        .ok_or("release has no AetherMode.exe asset to install (attach the exe to the release)")?;
    Ok(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes,
        asset,
    })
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
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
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
    if sha256_hex(bytes) != *want {
        return Err("download SHA-256 does not match the release digest".into());
    }
    Ok(())
}

pub fn old_exe_path(exe: &Path) -> PathBuf {
    let mut s = exe.as_os_str().to_os_string();
    s.push(".old");
    PathBuf::from(s)
}

/// Replace `exe` with `new_exe`: running exe -> .old, new -> exe.
/// On any failure the original is restored. Caller restarts afterwards;
/// the .old file is cleaned on next launch (it is the running image
/// until then, so it cannot be deleted now).
pub fn replace_exe(exe: &Path, new_exe: &Path) -> Result<(), String> {
    let old = old_exe_path(exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("could not move current exe aside: {e}"))?;
    match std::fs::rename(new_exe, exe).or_else(|_| {
        std::fs::copy(new_exe, exe)
            .map(|_| ())
            .and_then(|_| std::fs::remove_file(new_exe).or(Ok(())))
    }) {
        Ok(()) => {
            // Marker proves the .old file is ours, so the next launch
            // may delete it. Best-effort: a missing marker only leaves
            // the old exe behind, never a broken install.
            let _ = std::fs::write(old_marker_path(exe), b"aethermode update");
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(exe);
            let _ = std::fs::rename(&old, exe);
            Err(format!("could not install new exe, original restored: {e}"))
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
        let marker = old_marker_path(&exe);
        if marker.exists() {
            let _ = std::fs::remove_file(old_exe_path(&exe));
            let _ = std::fs::remove_file(marker);
        }
    }
}

pub fn check_latest() -> Result<Release, String> {
    let body = https_get(RELEASES_API, 2 * 1024 * 1024)?;
    let text = String::from_utf8(body).map_err(|_| "release data is not text".to_string())?;
    parse_release_json(&text)
}

/// Download + verify + install. Returns the installed exe path; the
/// caller spawns it and exits. Never called without a user click.
pub fn download_and_install(release: &Release) -> Result<PathBuf, String> {
    let bytes = https_get(&release.asset.url, 64 * 1024 * 1024)?;
    verify_download(&bytes, &release.asset)?;
    let exe = std::env::current_exe().map_err(|e| format!("own exe path unknown: {e}"))?;
    let dir = exe
        .parent()
        .ok_or("own exe has no folder")?
        .join("AetherMode-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("update folder: {e}"))?;
    // Unique staging name, created exclusively: a pre-planted file or
    // junction at a predictable path is never written through.
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);
    let staged = dir.join(format!(
        "AetherMode-new-{}-{}.exe",
        std::process::id(),
        STAGE_COUNTER.fetch_add(1, AtomicOrdering::Relaxed)
    ));
    let write_staged = (|| -> Result<(), String> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
            .map_err(|e| format!("write update: {e}"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("write update: {e}"))
    })();
    if let Err(e) = write_staged {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    // Re-verify the staged file from disk, not just the bytes in
    // memory, so what gets installed is what was checked.
    let staged_bytes = std::fs::read(&staged).map_err(|e| format!("read staged update: {e}"))?;
    if let Err(e) = verify_download(&staged_bytes, &release.asset) {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    replace_exe(&exe, &staged)?;
    let _ = std::fs::remove_dir(&dir);
    Ok(exe)
}

#[cfg(windows)]
fn https_get(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    if !update_url_allowed(url) {
        return Err("update URL host is not allowed".into());
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or("only https update URLs are allowed")?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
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
        let connect = WinHttpConnect(session, wide(host).as_ptr(), 443, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("update check could not connect".into());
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
            WinHttpCloseHandle(session);
            return Err("update check could not open request".into());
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
        let result = (|| -> Result<Vec<u8>, String> {
            if sent == 0 || WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
                return Err("no answer from GitHub (offline?)".into());
            }
            let mut status: u32 = 0;
            let mut len = 4u32;
            WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status as *mut u32 as *mut std::ffi::c_void,
                &mut len,
                std::ptr::null_mut(),
            );
            if status == 404 {
                return Err("no GitHub release found yet".into());
            }
            if !(200..300).contains(&status) {
                return Err(format!("GitHub answered HTTP {status}"));
            }
            let mut out = Vec::new();
            let mut buf = [0u8; 16384];
            loop {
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
                if out.len() > max_bytes {
                    return Err("download larger than allowed".into());
                }
            }
            Ok(out)
        })();
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        result
    }
}

#[cfg(not(windows))]
fn https_get(_url: &str, _max_bytes: usize) -> Result<Vec<u8>, String> {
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
        assert_eq!(r.asset.sha256.as_deref(), Some(&"a".repeat(64)[..]));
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
        // Missing staged file: original must come back.
        assert!(replace_exe(&exe, &dir.join("missing.exe")).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ-new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
