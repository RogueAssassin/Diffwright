//! Records build facts for the About window: the target system and the build date.

use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown".into());
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "unknown".into());
    // SOURCE_DATE_EPOCH lets reproducible builds pin the date
    let secs = std::env::var("SOURCE_DATE_EPOCH").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    println!("cargo:rustc-env=DW_TARGET={target}");
    println!("cargo:rustc-env=DW_PROFILE={profile}");
    println!("cargo:rustc-env=DW_BUILD_DATE={y:04}-{m:02}-{d:02}");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
    windows_resources();
}

/// Publisher and version details for the Windows .exe. Unsigned or anonymous
/// binaries score badly with endpoint protection and SmartScreen.
#[cfg(windows)]
fn windows_resources() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // no manifest here: Rust already embeds one (asInvoker, long paths), and a second one fails to link
    res.set("CompanyName", "Stephen Feil (RogueAssassin)")
        .set("ProductName", "Diffwright")
        .set("FileDescription", "Diffwright File Compare")
        .set("LegalCopyright", "Copyright (c) 2026 Stephen Feil (RogueAssassin)")
        .set("OriginalFilename", "diffwright.exe");
    // absent only on the very first build, before make-icons.ps1 has drawn it
    if std::path::Path::new("packaging/icons/diffwright.ico").exists() {
        // shown by Explorer, the Start menu, shortcuts and the installed-apps list
        res.set_icon("packaging/icons/diffwright.ico");
    }
    println!("cargo:rerun-if-changed=packaging/icons/diffwright.ico");
    // The GNU toolchain needs MinGW's windres and ar; set DW_WINDRES / DW_AR if they aren't on PATH.
    if let Ok(windres) = std::env::var("DW_WINDRES") {
        res.set_windres_path(&windres);
    }
    if let Ok(ar) = std::env::var("DW_AR") {
        res.set_ar_path(&ar);
    }
    res.compile().expect("embedding Windows version resources");
}

#[cfg(not(windows))]
fn windows_resources() {}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian calendar.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
