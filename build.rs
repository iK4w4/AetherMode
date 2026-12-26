// Copyright (c) 2026 iK4w4. Licensed under the PolyForm Noncommercial License 1.0.0; see LICENSE.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/aethermode.ico");
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-changed=assets/icon-64.rgba");
    println!("cargo:rerun-if-changed=assets/icon-128.rgba");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    // Build scripts run on the host: cfg(windows) is false when cross-building
    // from Linux. Gate on the target OS env var instead.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Fail loudly: a Windows build without its icon or manifest must
        // never ship silently.
        for required in ["assets/aethermode.ico", "assets/app.manifest"] {
            if !std::path::Path::new(required).is_file() {
                panic!("required resource missing: {required}");
            }
        }
        // Keep the manifest assembly version in sync with Cargo.toml so the
        // two can never drift apart again.
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
        let manifest =
            std::fs::read_to_string("assets/app.manifest").expect("read assets/app.manifest");
        let manifest = replace_assembly_version(&manifest, &format!("{version}.0"));
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR set by cargo");
        let manifest_path = format!("{out_dir}/app.manifest");
        std::fs::write(&manifest_path, manifest).expect("write synced manifest");
        let root = std::env::current_dir().expect("current dir");
        let ico = root.join("assets/aethermode.ico");
        // Version resource: Explorer, Task Manager and file properties read
        // this, and without it the exe shows no version at all. Built from
        // CARGO_PKG_VERSION so it can never drift from Cargo.toml.
        let v = version.split('.').collect::<Vec<_>>();
        let num = |i: usize| -> String {
            v.get(i)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0)
                .to_string()
        };
        let ver_tuple = format!("{},{},{},{}", num(0), num(1), num(2), 0);
        let version_info = format!(
            "1 VERSIONINFO\n\
FILEVERSION {ver_tuple}\n\
PRODUCTVERSION {ver_tuple}\n\
FILEOS 0x40004\n\
FILETYPE 0x1\n\
BEGIN\n\
  BLOCK \"StringFileInfo\"\n\
  BEGIN\n\
    BLOCK \"040904b0\"\n\
    BEGIN\n\
      VALUE \"CompanyName\", \"iK4w4\"\n\
      VALUE \"LegalCopyright\", \"Copyright (c) 2026 iK4w4\"\n\
      VALUE \"FileDescription\", \"AetherMode\"\n\
      VALUE \"FileVersion\", \"{version}\"\n\
      VALUE \"InternalName\", \"AetherMode\"\n\
      VALUE \"OriginalFilename\", \"AetherMode.exe\"\n\
      VALUE \"ProductName\", \"AetherMode\"\n\
      VALUE \"ProductVersion\", \"{version}\"\n\
    END\n\
  END\n\
  BLOCK \"VarFileInfo\"\n\
  BEGIN\n\
    VALUE \"Translation\", 0x409, 1200\n\
  END\n\
END\n"
        );
        let rc = format!(
            "1 ICON \"{}\"\n1 24 \"{}\"\n{version_info}",
            ico.display().to_string().replace('\\', "\\\\"),
            manifest_path.replace('\\', "\\\\")
        );
        let rc_path = format!("{out_dir}/app.rc");
        std::fs::write(&rc_path, rc).expect("write resource script");
        // Hybrid-graphics opt-out exports (see the NvOptimusEnablement /
        // AmdPowerXpressRequestHighPerformance statics in main.rs): a
        // plain #[no_mangle] static does NOT reach the exe's export
        // table on its own (verified: a linked test DLL shows empty
        // exports without this file), and the Optimus / AMD driver only
        // sees exported symbols — so the opt-out would silently do
        // nothing. A .def file with DATA exports puts both names in the
        // export table, where the driver reads them at process start.
        // MSVC link only: the real Windows build is msvc (xwin).
        if std::env::var("TARGET").unwrap_or_default().contains("msvc") {
            let def_path = format!("{out_dir}/gpu-opt-out.def");
            std::fs::write(
                &def_path,
                "EXPORTS\n    NvOptimusEnablement DATA\n    AmdPowerXpressRequestHighPerformance DATA\n",
            )
            .expect("write gpu opt-out .def");
            println!("cargo:rustc-link-arg=/DEF:{def_path}");
        }
        // The icon, manifest and version resource are embedded when a Windows
        // resource compiler is available. A cross-check from another host
        // without windres still compiles the Rust code; only the resource is
        // skipped, and the warning says so.
        if let Err(e) = embed_resource::compile(&rc_path, embed_resource::NONE).manifest_required()
        {
            // A real MSVC build must never ship silently without its icon,
            // manifest and version resource. Only a foreign-host cross-check
            // (no resource compiler) may skip, and it says so.
            let target = std::env::var("TARGET").unwrap_or_default();
            if target.contains("msvc") {
                panic!("resource embed failed for {target}: {e}");
            }
            println!("cargo:warning=resource embed skipped (no Windows resource compiler): {e}");
        }
    }
}

/// Replace the version="..." inside <assemblyIdentity .../> only.
fn replace_assembly_version(manifest: &str, version: &str) -> String {
    // Loud failure: shipping a manifest whose assembly version silently
    // stayed behind is worse than not building.
    let start = manifest
        .find("<assemblyIdentity")
        .expect("app.manifest has no assemblyIdentity element");
    let rel = manifest[start..]
        .find("version=\"")
        .expect("assemblyIdentity has no version attribute");
    let vstart = start + rel + "version=\"".len();
    let vend_rel = manifest[vstart..]
        .find('"')
        .expect("assemblyIdentity version is not closed");
    format!(
        "{}{}{}",
        &manifest[..vstart],
        version,
        &manifest[vstart + vend_rel..]
    )
}
