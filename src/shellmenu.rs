//! The "Select left side" / "Compare with <name>" pair in the Explorer right-click menu.
//!
//! "Select Left Side for Diffwright" is a fixed menu entry made by the installer. It runs
//! `diffwright --select-left <path>`, which remembers the path in the settings folder and adds a second
//! entry for the current user, "Compare with <name>", that runs `diffwright --compare-left <path>`. That
//! entry is removed again as soon as it is used, or when another left side is chosen. Only the current
//! user's own menu entries (HKCU\Software\Classes) are touched, and only on Windows.

use std::path::{Path, PathBuf};

const FILE_VERB: &str = r"Software\Classes\*\shell\DiffwrightCompareWith";
const FOLDER_VERB: &str = r"Software\Classes\Directory\shell\DiffwrightCompareWith";

fn selection_file() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("left-selection.txt"))
}

/// The menu text: the name is cut short and `&` is doubled so Windows does not read it as a shortcut key.
pub fn compare_label(name: &str) -> String {
    let short: String = if name.chars().count() > 40 {
        let head: String = name.chars().take(37).collect();
        format!("{head}...")
    } else {
        name.to_string()
    };
    format!("Compare with {}", short.replace('&', "&&"))
}

/// Remembers `path` as the left side and shows "Compare with <name>" for the right kind of item.
pub fn select_left(path: &str) {
    if let Some(f) = selection_file() {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, path);
    }
    let p = Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string());
    let (show, hide) = if p.is_dir() { (FOLDER_VERB, FILE_VERB) } else { (FILE_VERB, FOLDER_VERB) };
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        let exe = exe.to_string_lossy().into_owned();
        win::delete_tree(hide);
        win::set(show, None, &compare_label(&name));
        win::set(show, Some("Icon"), &format!("{exe},0"));
        win::set(&format!(r"{show}\command"), None, &format!("\"{exe}\" --compare-left \"%1\""));
    }
    #[cfg(not(windows))]
    let _ = (show, hide, name);
}

/// Returns the remembered left side, if it still exists, and forgets it (menu entry included).
pub fn take_left() -> Option<String> {
    let f = selection_file()?;
    let path = std::fs::read_to_string(&f).ok()?.trim().to_string();
    clear();
    Path::new(&path).exists().then_some(path)
}

pub fn clear() {
    if let Some(f) = selection_file() {
        let _ = std::fs::remove_file(f);
    }
    #[cfg(windows)]
    {
        win::delete_tree(FILE_VERB);
        win::delete_tree(FOLDER_VERB);
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    type Hkey = isize;
    /// HKEY_CURRENT_USER
    const HKCU: Hkey = 0x8000_0001u32 as i32 as isize;
    const KEY_WRITE: u32 = 0x0002_0006;
    const REG_SZ: u32 = 1;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(key: Hkey, sub: *const u16, reserved: u32, class: *const u16, options: u32, sam: u32, security: *const c_void, out: *mut Hkey, disposition: *mut u32) -> i32;
        fn RegSetValueExW(key: Hkey, name: *const u16, reserved: u32, kind: u32, data: *const u8, len: u32) -> i32;
        fn RegCloseKey(key: Hkey) -> i32;
        fn RegDeleteTreeW(key: Hkey, sub: *const u16) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Sets a text value (the key's default value when `name` is None), creating the key if needed.
    pub fn set(sub: &str, name: Option<&str>, value: &str) {
        let sub = wide(sub);
        let name = name.map(wide);
        let data = wide(value);
        let mut key: Hkey = 0;
        // SAFETY: all pointers are to NUL-terminated UTF-16 buffers or locals that outlive the calls, and
        // the key handle is closed before returning.
        unsafe {
            if RegCreateKeyExW(HKCU, sub.as_ptr(), 0, std::ptr::null(), 0, KEY_WRITE, std::ptr::null(), &mut key, std::ptr::null_mut()) != 0 {
                return;
            }
            RegSetValueExW(key, name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32);
            RegCloseKey(key);
        }
    }

    pub fn delete_tree(sub: &str) {
        let sub = wide(sub);
        // SAFETY: `sub` is a NUL-terminated UTF-16 string that outlives the call. A missing key is fine.
        unsafe { RegDeleteTreeW(HKCU, sub.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_escapes_and_shortens() {
        assert_eq!(compare_label("a&b.txt"), "Compare with a&&b.txt");
        let long = "x".repeat(60);
        assert!(compare_label(&long).ends_with("..."));
        assert_eq!(compare_label(&long).chars().count(), "Compare with ".len() + 40);
    }
}
