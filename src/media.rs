//! Reads what an audio or picture file says about itself: its tags and properties.
//!
//! Audio (and the sound of MP4 video) is read by the `lofty` crate, pictures by `image`. Files are only read.

use crate::version::Details;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{ItemValue, Tag};
use std::path::Path;

/// "TrackTitle" reads as "Track title".
fn words(name: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in name.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
        before = c;
    }
    out
}

fn length(d: std::time::Duration) -> String {
    let ms = d.as_millis();
    format!("{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// Adds a tag's items; names an earlier tag already gave are left alone.
fn add_tag(tag: &Tag, out: &mut Details) {
    let mut found: Details = Vec::new();
    for item in tag.items() {
        let value = match item.value() {
            ItemValue::Text(s) | ItemValue::Locator(s) => s.trim().to_string(),
            ItemValue::Binary(b) => format!("{} bytes of data", b.len()),
        };
        let name = words(&format!("{:?}", item.key()));
        match found.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) => {
                v.push_str("; ");
                v.push_str(&value);
            }
            None => found.push((name, value)),
        }
    }
    found.retain(|(name, _)| !out.iter().any(|(n, _)| n == name));
    out.extend(found);
}

fn audio(path: &Path) -> Result<Details, String> {
    let file = Probe::open(path).and_then(|p| Ok(p.guess_file_type()?)).map_err(|e| e.to_string())?.read().map_err(|e| e.to_string())?;
    let mut out: Details = Vec::new();
    let primary = file.primary_tag();
    let others = file.tags().iter().filter(|t| primary.is_none_or(|p| p.tag_type() != t.tag_type()));
    for tag in primary.into_iter().chain(others) {
        add_tag(tag, &mut out);
    }
    let pictures: Vec<usize> = file.tags().iter().flat_map(|t| t.pictures()).map(|p| p.data().len()).collect();
    let p = file.properties();
    let tags: Vec<String> = file.tags().iter().map(|t| format!("{:?}", t.tag_type())).collect();
    let mut add = |name: &str, value: String| out.push((name.to_string(), value));
    add("Format", format!("{:?}", file.file_type()));
    add("Tag formats", if tags.is_empty() { "None".into() } else { tags.join(", ") });
    if !pictures.is_empty() {
        add("Embedded pictures", format!("{} ({} bytes)", pictures.len(), pictures.iter().sum::<usize>()));
    }
    add("Length", length(p.duration()));
    if let Some(n) = p.audio_bitrate().or(p.overall_bitrate()) {
        add("Bit rate", format!("{n} kbps"));
    }
    if let Some(n) = p.sample_rate() {
        add("Sample rate", format!("{n} Hz"));
    }
    if let Some(n) = p.channels() {
        add("Channels", n.to_string());
    }
    if let Some(n) = p.bit_depth() {
        add("Bit depth", n.to_string());
    }
    Ok(out)
}

fn picture(path: &Path) -> Option<Details> {
    let reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let format = reader.format()?;
    let (w, h) = reader.into_dimensions().ok()?;
    Some(vec![("Format".into(), format!("{format:?}")), ("Width".into(), format!("{w} px")), ("Height".into(), format!("{h} px"))])
}

/// Everything known about the media file at `path`.
pub fn details(path: &Path) -> Result<Details, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?.len();
    let mut out = match picture(path) {
        Some(d) => d,
        None => audio(path).map_err(|e| format!("Not a media file this can read: {e}"))?,
    };
    out.push(("Size in bytes".into(), size.to_string()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(d: &'a Details, key: &str) -> &'a str {
        d.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v)
    }

    /// Half a second of 8 kHz mono silence with a title.
    fn wav() -> Vec<u8> {
        fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
            let mut c = id.to_vec();
            c.extend((body.len() as u32).to_le_bytes());
            c.extend(body);
            c
        }
        let mut fmt = Vec::new();
        for (v, n) in [(1u32, 2), (1, 2), (8000, 4), (16000, 4), (2, 2), (16, 2)] {
            fmt.extend(&v.to_le_bytes()[..n]);
        }
        let mut info = b"INFO".to_vec();
        info.extend(chunk(b"INAM", b"Test tone\0"));
        let mut riff = b"WAVE".to_vec();
        riff.extend(chunk(b"fmt ", &fmt));
        riff.extend(chunk(b"LIST", &info));
        riff.extend(chunk(b"data", &[0; 8000]));
        chunk(b"RIFF", &riff)
    }

    #[test]
    fn reads_audio_tags_and_picture_sizes() {
        let dir = std::env::temp_dir().join(format!("diffwright-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sound = dir.join("tone.wav");
        std::fs::write(&sound, wav()).unwrap();
        let d = details(&sound).unwrap();
        assert_eq!(value(&d, "Track title"), "Test tone", "{d:?}");
        assert_eq!((value(&d, "Sample rate"), value(&d, "Channels"), value(&d, "Length")), ("8000 Hz", "1", "0:00.500"));

        let pic = dir.join("dot.png");
        image::RgbaImage::new(3, 2).save(&pic).unwrap();
        let d = details(&pic).unwrap();
        assert_eq!((value(&d, "Width"), value(&d, "Height")), ("3 px", "2 px"));

        let junk = dir.join("junk.mp3");
        std::fs::write(&junk, "not audio at all").unwrap();
        assert!(details(&junk).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
