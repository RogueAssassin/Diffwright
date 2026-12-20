//! Small shared helpers: file reading, formatting, and the colour palette.

use eframe::egui::Color32;
use std::path::Path;
use std::time::SystemTime;

/// A text file, with what is needed to save it back unharmed.
#[derive(Default)]
pub struct TextFile {
    pub text: String,
    pub bom: bool,
    /// Not valid UTF-8: unreadable bytes were replaced, so it must never be written back.
    pub lossy: bool,
}

pub fn read_text_file(path: &str) -> Result<TextFile, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if bom { &bytes[3..] } else { &bytes[..] };
    let lossy = std::str::from_utf8(body).is_err();
    Ok(TextFile { text: String::from_utf8_lossy(body).into_owned(), bom, lossy })
}

pub fn write_text_file(path: &str, text: &str, bom: bool) -> std::io::Result<()> {
    let mut bytes = if bom { vec![0xEF, 0xBB, 0xBF] } else { Vec::new() };
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes)
}
/// Looks like a binary file: contains NUL bytes in the first 8 KiB.
pub fn looks_binary(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut buf = [0u8; 8192];
    let n = f.read(&mut buf).unwrap_or(0);
    buf[..n].contains(&0)
}

pub fn is_image(path: &str) -> bool {
    let p = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".bmp", ".gif"].iter().any(|e| p.ends_with(e))
}

pub fn human_size(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", U[i]) }
}

/// "YYYY-MM-DD HH:MM" in UTC.
pub fn fmt_time(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return String::new() };
    let secs = match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => return String::new(),
    };
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // civil-from-days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, (rem % 3600) / 60)
}

pub struct Palette {
    pub changed_bg: Color32,
    pub changed_strong: Color32,
    pub left_only_bg: Color32,
    pub right_only_bg: Color32,
    pub filler_bg: Color32,
    pub gutter: Color32,
    pub accent: Color32,
    pub muted: Color32,
    pub current_outline: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            changed_bg: Color32::from_rgb(70, 38, 44),
            changed_strong: Color32::from_rgb(150, 52, 64),
            left_only_bg: Color32::from_rgb(34, 54, 78),
            right_only_bg: Color32::from_rgb(34, 72, 62),
            filler_bg: Color32::from_rgb(30, 31, 36),
            gutter: Color32::from_rgb(110, 116, 130),
            accent: Color32::from_rgb(110, 168, 254),
            muted: Color32::from_rgb(140, 146, 160),
            current_outline: Color32::from_rgb(255, 205, 90),
        }
    } else {
        Palette {
            changed_bg: Color32::from_rgb(255, 228, 230),
            changed_strong: Color32::from_rgb(246, 150, 160),
            left_only_bg: Color32::from_rgb(220, 236, 255),
            right_only_bg: Color32::from_rgb(214, 244, 232),
            filler_bg: Color32::from_rgb(238, 239, 243),
            gutter: Color32::from_rgb(120, 126, 140),
            accent: Color32::from_rgb(30, 90, 200),
            muted: Color32::from_rgb(110, 116, 130),
            current_outline: Color32::from_rgb(210, 140, 0),
        }
    }
}

pub fn file_name(p: &str) -> String {
    Path::new(p)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_files_keep_their_mark_and_flag_bad_bytes() {
        let dir = std::env::temp_dir().join(format!("diffwright-util-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.txt").to_string_lossy().into_owned();
        write_text_file(&p, "hi\r\n", true).unwrap();
        let f = read_text_file(&p).unwrap();
        assert!(f.bom && !f.lossy && f.text == "hi\r\n");
        std::fs::write(&p, [0x63, 0xE9]).unwrap();
        assert!(read_text_file(&p).unwrap().lossy);
        std::fs::remove_dir_all(dir).unwrap();
    }
}