//! Reads registry data for Registry Compare: `.reg` files on any system, and live keys on Windows.
//!
//! Nothing is ever written to the registry. A live key is read by asking Windows' own `reg.exe` to export it
//! to a temporary file, which is deleted as soon as it has been read.

use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::Lines;

/// Larger exports are refused rather than read into memory.
const MAX_BYTES: u64 = 100 * 1024 * 1024;

const HIVES: [(&str, &str); 5] = [("HKLM", "HKEY_LOCAL_MACHINE"), ("HKCU", "HKEY_CURRENT_USER"), ("HKCR", "HKEY_CLASSES_ROOT"), ("HKU", "HKEY_USERS"), ("HKCC", "HKEY_CURRENT_CONFIG")];

#[derive(Debug, Default, Clone)]
pub struct Key {
    pub path: String,
    /// Lower-cased name to (name, type and data). The default value's name is empty.
    pub values: BTreeMap<String, (String, String)>,
}

/// Lower-cased key path to the key.
pub type Reg = BTreeMap<String, Key>;

/// `hklm\Software\` as `HKEY_LOCAL_MACHINE\Software`, or `None` if it does not name a registry key.
pub fn full_key(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('\\');
    let (hive, rest) = text.split_once('\\').map_or((text, None), |(h, r)| (h, Some(r)));
    let hive = HIVES.iter().find(|(short, long)| hive.eq_ignore_ascii_case(short) || hive.eq_ignore_ascii_case(long))?.1;
    Some(rest.map_or_else(|| hive.to_string(), |r| format!("{hive}\\{r}")))
}

/// The text of a `.reg` file, which is usually UTF-16.
pub fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

/// A quoted string starting after its opening quote, taking further lines if it spans them.
/// Returns the string and what follows the closing quote.
fn quoted(first: &str, lines: &mut Peekable<Lines>) -> Option<(String, String)> {
    let mut out = String::new();
    let mut line = first.to_string();
    loop {
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some((out, chars.as_str().to_string())),
                '\\' => out.push(chars.next()?),
                c => out.push(c),
            }
        }
        out.push('\n');
        line = lines.next()?.to_string();
    }
}

/// `hex(t):` data as text a person can read. `wide` is false for the old ANSI file format.
fn typed(kind: u32, bytes: &[u8], wide: bool) -> String {
    let text = || {
        let s = if wide { utf16(bytes) } else { String::from_utf8_lossy(bytes).into_owned() };
        s.trim_end_matches('\0').to_string()
    };
    let hex = || bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
    match kind {
        1 => format!("REG_SZ: {}", text()),
        2 => format!("REG_EXPAND_SZ: {}", text()),
        7 => format!("REG_MULTI_SZ: {}", text().split('\0').collect::<Vec<_>>().join(" | ")),
        3 => format!("REG_BINARY: {}", hex()),
        4 if bytes.len() == 4 => dword(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        11 if bytes.len() == 8 => {
            let n = bytes.iter().rev().fold(0u64, |n, b| n << 8 | u64::from(*b));
            format!("REG_QWORD: {n} (0x{n:x})")
        }
        0 => format!("REG_NONE: {}", hex()),
        n => format!("Type {n}: {}", hex()),
    }
}

fn dword(n: u32) -> String {
    format!("REG_DWORD: {n} (0x{n:x})")
}

fn data(first: &str, lines: &mut Peekable<Lines>, wide: bool) -> Option<String> {
    let first = first.trim_start();
    if let Some(rest) = first.strip_prefix('"') {
        return quoted(rest, lines).map(|(s, _)| format!("REG_SZ: {s}"));
    }
    if let Some(n) = first.strip_prefix("dword:") {
        return u32::from_str_radix(n.trim(), 16).ok().map(dword);
    }
    let (kind, rest) = match first.strip_prefix("hex:") {
        Some(rest) => (3, rest),
        None => {
            let (kind, rest) = first.strip_prefix("hex(")?.split_once("):")?;
            (u32::from_str_radix(kind, 16).ok()?, rest)
        }
    };
    // long data continues on the next line after a trailing backslash
    let mut hex = rest.trim().to_string();
    while hex.ends_with('\\') {
        hex.pop();
        hex.push_str(lines.next()?.trim());
    }
    let bytes: Option<Vec<u8>> = hex.split(',').map(str::trim).filter(|b| !b.is_empty()).map(|b| u8::from_str_radix(b, 16).ok()).collect();
    Some(typed(kind, &bytes?, wide))
}

/// Reads the text of a `.reg` file. Deletion entries are shown as such; unreadable lines are an error.
pub fn parse(text: &str) -> Result<Reg, String> {
    let mut lines = text.lines().peekable();
    let header = lines.next().unwrap_or_default().trim();
    let wide = header.starts_with("Windows Registry Editor Version 5");
    if !wide && header != "REGEDIT4" {
        return Err("Not a registry export: the first line is not a .reg header".into());
    }
    let mut out = Reg::new();
    let mut current: Option<String> = None;
    while let Some(line) = lines.next() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let bad = || format!("Cannot read this line: {}", line.chars().take(80).collect::<String>());
        if let Some(key) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let (key, deleted) = key.strip_prefix('-').map_or((key, false), |k| (k, true));
            let path = full_key(key).ok_or_else(bad)?;
            let id = path.to_lowercase();
            let entry = out.entry(id.clone()).or_insert_with(|| Key { path, ..Default::default() });
            if deleted {
                entry.values.insert("\u{0}".into(), ("(key)".into(), "Deleted by this file".into()));
            }
            current = Some(id);
            continue;
        }
        let (name, rest) = if let Some(rest) = line.strip_prefix('@') {
            (String::new(), rest.to_string())
        } else {
            quoted(line.strip_prefix('"').ok_or_else(bad)?, &mut lines).ok_or_else(bad)?
        };
        let rest = rest.trim_start().strip_prefix('=').ok_or_else(bad)?;
        let value = if rest.trim() == "-" { "Deleted by this file".to_string() } else { data(rest, &mut lines, wide).ok_or_else(bad)? };
        let key = current.as_ref().and_then(|id| out.get_mut(id)).ok_or_else(bad)?;
        key.values.insert(name.to_lowercase(), (name, value));
    }
    Ok(out)
}

#[cfg(windows)]
fn export(key: &str) -> Result<Vec<u8>, String> {
    use std::os::windows::process::CommandExt;
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    const NO_WINDOW: u32 = 0x0800_0000;

    let file = std::env::temp_dir().join(format!("diffwright-reg-{}-{}.reg", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    // the full path, so that no other reg.exe on the search path is run
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let out = std::process::Command::new(std::path::Path::new(&root).join(r"System32\reg.exe"))
        .arg("export")
        .arg(key)
        .arg(&file)
        .arg("/y")
        .creation_flags(NO_WINDOW)
        .output();
    let result = match out {
        Err(e) => Err(format!("Cannot run reg.exe: {e}")),
        Ok(o) if !o.status.success() => Err(format!("Cannot read {key}: {}", String::from_utf8_lossy(&o.stderr).trim())),
        Ok(_) => read_limited(&file),
    };
    // the export can hold private settings, so it does not stay on disk
    let _ = std::fs::remove_file(&file);
    result
}

#[cfg(not(windows))]
fn export(_key: &str) -> Result<Vec<u8>, String> {
    Err("Live registry keys can be read only on Windows; choose a .reg file".into())
}

fn read_limited(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    if size > MAX_BYTES {
        return Err(format!("Too large to compare (over {}); choose a smaller key", crate::util::human_size(MAX_BYTES)));
    }
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// What a path box names: a live key, or a `.reg` file.
pub fn load(source: &str) -> Result<Reg, String> {
    let bytes = match full_key(source) {
        Some(key) => export(&key)?,
        None => read_limited(std::path::Path::new(source))?,
    };
    parse(&decode(&bytes))
}

/// Rewrites key paths relative to `root`, so that two different live keys line up.
pub fn relative_to(reg: Reg, root: &str) -> Reg {
    let lower = root.to_lowercase();
    reg.into_iter()
        .map(|(id, mut key)| {
            let id = id.strip_prefix(&lower).map_or(id.clone(), str::to_string);
            key.path = key.path.get(root.len()..).filter(|_| key.path.to_lowercase().starts_with(&lower)).map_or(key.path.clone(), |rest| if rest.is_empty() { "(chosen key)".into() } else { rest.trim_start_matches('\\').to_string() });
            (id, key)
        })
        .collect()
}

/// One line of the comparison: a key heading (`name` is `None`) or a value. A side without it is `None`.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub name: Option<String>,
    pub left: Option<String>,
    pub right: Option<String>,
    pub differs: bool,
}

/// Every key and value of either side. A heading differs when anything under that key does.
pub fn compare(left: &Reg, right: &Reg) -> Vec<Row> {
    let mut ids: Vec<&String> = left.keys().chain(right.keys()).collect();
    ids.sort();
    ids.dedup();
    let mut out = Vec::new();
    for id in ids {
        let (l, r) = (left.get(id), right.get(id));
        let Some(path) = l.or(r).map(|k| k.path.clone()) else { continue };
        let mut names: Vec<&String> = l.into_iter().chain(r).flat_map(|k| k.values.keys()).collect();
        names.sort();
        names.dedup();
        let head = out.len();
        let mut differs = l.is_some() != r.is_some();
        out.push(Row { key: path.clone(), name: None, left: l.map(|_| String::new()), right: r.map(|_| String::new()), differs });
        for n in names {
            let (a, b) = (l.and_then(|k| k.values.get(n)), r.and_then(|k| k.values.get(n)));
            let Some(name) = a.or(b).map(|v| v.0.clone()) else { continue };
            let (a, b) = (a.map(|v| v.1.clone()), b.map(|v| v.1.clone()));
            let changed = a != b;
            differs |= changed;
            out.push(Row { key: path.clone(), name: Some(name), left: a, right: b, differs: changed });
        }
        out[head].differs = differs;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Windows Registry Editor Version 5.00\r\n\r\n; note\r\n[HKEY_CURRENT_USER\\Software\\Demo]\r\n@=\"default\"\r\n\"Quote \\\"x\\\"\"=\"C:\\\\dir\"\r\n\"Count\"=dword:0000000a\r\n\"Big\"=hex(b):01,00,00,00,00,00,00,00\r\n\"List\"=hex(7):61,00,00,00,\\\r\n  62,00,00,00,00,00\r\n\"Two\"=\"first\r\nsecond\"\r\n\"Gone\"=-\r\n\r\n[-HKCU\\Software\\Old]\r\n";

    #[test]
    fn reads_every_kind_of_value() {
        let reg = parse(SAMPLE).unwrap();
        let demo = &reg[r"hkey_current_user\software\demo"];
        let get = |n: &str| demo.values[n].1.as_str();
        assert_eq!(get(""), "REG_SZ: default");
        assert_eq!(get("quote \"x\""), r"REG_SZ: C:\dir");
        assert_eq!(get("count"), "REG_DWORD: 10 (0xa)");
        assert_eq!(get("big"), "REG_QWORD: 1 (0x1)");
        assert_eq!(get("list"), "REG_MULTI_SZ: a | b");
        assert_eq!(get("two"), "REG_SZ: first\nsecond");
        assert_eq!(get("gone"), "Deleted by this file");
        assert!(reg.contains_key(r"hkey_current_user\software\old"));
    }

    #[test]
    fn damaged_text_is_an_error_not_a_crash() {
        assert!(parse("hello").is_err());
        for n in 0..SAMPLE.len() {
            let _ = SAMPLE.get(..n).map(parse);
        }
        assert!(parse("REGEDIT4\n\"a\"=\"b\"\n").is_err(), "a value before any key");
        assert!(full_key("C:\\Users\\a.reg").is_none());
        assert_eq!(full_key(r"hklm\Software\").unwrap(), r"HKEY_LOCAL_MACHINE\Software");
    }

    #[test]
    fn two_keys_line_up_and_differences_are_marked() {
        let side = |root: &str, v: u32| relative_to(parse(&format!("REGEDIT4\n[{root}]\n\"Same\"=\"1\"\n\"V\"=dword:{v:x}\n")).unwrap(), root);
        let rows = compare(&side(r"HKEY_CURRENT_USER\A", 1), &side(r"HKEY_LOCAL_MACHINE\B", 2));
        let got: Vec<(Option<&str>, bool)> = rows.iter().map(|r| (r.name.as_deref(), r.differs)).collect();
        assert_eq!(got, [(None, true), (Some("Same"), false), (Some("V"), true)]);
    }

    #[cfg(windows)]
    #[test]
    fn reads_a_live_key() {
        let reg = load(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\UTC").unwrap();
        assert!(reg.values().any(|k| k.values.contains_key("display")), "{reg:?}");
        assert!(load(r"HKCU\Software\Diffwright-no-such-key").is_err());
    }
}
