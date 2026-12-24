//! Reads what a Windows program or library says about itself: the PE header and its version resource.
//!
//! The file is only read, never loaded or run, so this works on every system. Files are not trusted: every
//! offset is checked, and a damaged file gives an error or fewer details, never a crash.

/// Name and value pairs in the order they are shown.
pub type Details = Vec<(String, String)>;

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn align4(n: usize) -> usize {
    n.saturating_add(3) & !3
}

struct Pe {
    machine: u16,
    stamp: u32,
    characteristics: u16,
    subsystem: u16,
    bits: u8,
    signed: bool,
    /// The version resource, if there is one.
    version: Option<(usize, usize)>,
}

fn read_pe(d: &[u8]) -> Option<Pe> {
    if d.get(..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(d, 0x3C)? as usize;
    if d.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let sections = u16_at(d, coff + 2)?.min(96) as usize;
    let optional = coff + 20;
    let optional_len = u16_at(d, coff + 16)? as usize;
    let (bits, count_at, dirs_at) = match u16_at(d, optional)? {
        0x10B => (32, 92, 96),
        0x20B => (64, 108, 112),
        _ => return None,
    };
    let dirs = u32_at(d, optional + count_at)?;
    let dir = |i: u32| -> (u32, u32) {
        if i >= dirs {
            return (0, 0);
        }
        let at = optional + dirs_at + i as usize * 8;
        (u32_at(d, at).unwrap_or(0), u32_at(d, at + 4).unwrap_or(0))
    };
    let offset_of = |rva: u32| -> Option<usize> {
        (0..sections).find_map(|i| {
            let s = optional + optional_len + i * 40;
            let (size, start, raw_size, raw) = (u32_at(d, s + 8)?, u32_at(d, s + 12)?, u32_at(d, s + 16)?, u32_at(d, s + 20)?);
            let inside = rva >= start && rva - start < size.max(raw_size);
            inside.then(|| (raw as usize).checked_add((rva - start) as usize))?
        })
    };
    let resources = dir(2).0;
    let version = (resources != 0).then(|| offset_of(resources)).flatten().and_then(|base| {
        let (rva, size) = version_entry(d, base)?;
        Some((offset_of(rva)?, size as usize))
    });
    Some(Pe {
        machine: u16_at(d, coff)?,
        stamp: u32_at(d, coff + 4)?,
        characteristics: u16_at(d, coff + 18)?,
        subsystem: u16_at(d, optional + 68)?,
        bits,
        signed: dir(4).1 != 0,
        version,
    })
}

/// Walks type (16 = version), name and language to the first version resource.
fn version_entry(d: &[u8], base: usize) -> Option<(u32, u32)> {
    let mut at = base;
    for level in 0..3 {
        let entries = u16_at(d, at + 12)? as usize + u16_at(d, at + 14)? as usize;
        let next = (0..entries.min(4096)).find_map(|i| {
            let e = at + 16 + i * 8;
            let (id, to) = (u32_at(d, e)?, u32_at(d, e + 4)?);
            (level != 0 || id == 16).then_some(to)
        })?;
        let target = base.checked_add((next & 0x7FFF_FFFF) as usize)?;
        match (next & 0x8000_0000 != 0, level) {
            (true, 0 | 1) => at = target,
            (false, 2) => return Some((u32_at(d, target)?, u32_at(d, target + 4)?)),
            _ => return None,
        }
    }
    None
}

/// One block of the version resource: a key, a value and child blocks.
struct Block {
    key: String,
    value: usize,
    value_len: usize,
    is_text: bool,
    end: usize,
}

fn utf16(d: &[u8], mut at: usize, end: usize) -> (String, usize) {
    let mut units = Vec::new();
    while at + 2 <= end {
        let Some(u) = u16_at(d, at) else { break };
        at += 2;
        if u == 0 {
            break;
        }
        units.push(u);
    }
    (String::from_utf16_lossy(&units), at)
}

/// The block at `at`; offsets are relative to the start of the resource, `d`.
fn block(d: &[u8], at: usize, limit: usize) -> Option<Block> {
    let len = u16_at(d, at)? as usize;
    let end = at.checked_add(len)?.min(limit);
    if len < 6 || end <= at + 6 {
        return None;
    }
    let (key, after) = utf16(d, at + 6, end);
    Some(Block { key, value: align4(after), value_len: u16_at(d, at + 2)? as usize, is_text: u16_at(d, at + 4)? == 1, end })
}

fn children(d: &[u8], parent: &Block) -> Vec<Block> {
    let mut at = align4(parent.value.saturating_add(parent.value_len * if parent.is_text { 2 } else { 1 }));
    let mut out = Vec::new();
    while at + 6 <= parent.end && out.len() < 256 {
        let Some(b) = block(d, at, parent.end) else { break };
        at = align4(b.end);
        out.push(b);
    }
    out
}

fn version_details(d: &[u8], out: &mut Details) {
    let Some(root) = block(d, 0, d.len()).filter(|b| b.key == "VS_VERSION_INFO") else { return };
    let v = root.value;
    if u32_at(d, v) == Some(0xFEEF_04BD) {
        let four = |at: usize| {
            let (hi, lo) = (u32_at(d, v + at).unwrap_or(0), u32_at(d, v + at + 4).unwrap_or(0));
            format!("{}.{}.{}.{}", hi >> 16, hi & 0xFFFF, lo >> 16, lo & 0xFFFF)
        };
        out.push(("File version number".into(), four(8)));
        out.push(("Product version number".into(), four(16)));
    }
    for info in children(d, &root).into_iter().filter(|b| b.key == "StringFileInfo") {
        // the first language table; others repeat the same names
        let Some(table) = children(d, &info).into_iter().next() else { continue };
        for s in children(d, &table) {
            let (text, _) = utf16(d, s.value, s.end);
            out.push((s.key, text.trim().to_string()));
        }
    }
}

fn utc(stamp: u32) -> String {
    crate::util::fmt_time(std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(stamp as u64)))
}

/// Everything known about the program in `data`.
pub fn details(data: &[u8]) -> Result<Details, String> {
    let pe = read_pe(data).ok_or("Not a Windows program or library (.exe, .dll, .sys)")?;
    let mut out: Details = Vec::new();
    if let Some((at, len)) = pe.version {
        if let Some(block) = data.get(at..at.saturating_add(len).min(data.len())) {
            version_details(block, &mut out);
        }
    }
    if out.is_empty() {
        out.push(("Version resource".into(), "None".into()));
    }
    let machine = match pe.machine {
        0x14C => "x86",
        0x8664 => "x64",
        0xAA64 => "ARM64",
        0x1C4 => "ARM",
        _ => "Other",
    };
    let kind = if pe.characteristics & 0x2000 != 0 { "Library (DLL)" } else { "Program" };
    let subsystem = match pe.subsystem {
        1 => "Native (driver)",
        2 => "Windows",
        3 => "Console",
        _ => "Other",
    };
    for (k, v) in [
        ("Processor", format!("{machine}, {}-bit", pe.bits)),
        ("Type", kind.to_string()),
        ("Subsystem", subsystem.to_string()),
        // newer linkers may store a hash here in place of a time
        ("Header time stamp (UTC)", utc(pe.stamp)),
        ("Signature", if pe.signed { "Present (not verified)".into() } else { "None".into() }),
        ("Size in bytes", data.len().to_string()),
    ] {
        out.push((k.to_string(), v));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }

    fn pad(v: &mut Vec<u8>) {
        while v.len() % 4 != 0 {
            v.push(0);
        }
    }

    fn make(key: &str, value: &[u8], value_len: u16, text: u16, kids: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0, 0];
        b.extend(value_len.to_le_bytes());
        b.extend(text.to_le_bytes());
        b.extend(wide(key));
        pad(&mut b);
        b.extend(value);
        for k in kids {
            pad(&mut b);
            b.extend(k);
        }
        let len = (b.len() as u16).to_le_bytes();
        b[..2].copy_from_slice(&len);
        b
    }

    /// A small 64-bit DLL with one version resource.
    fn sample() -> Vec<u8> {
        let mut fixed = vec![0u8; 52];
        for (at, v) in [(0, 0xFEEF_04BDu32), (8, 0x0001_0002), (12, 0x0003_0004), (16, 0x0005_0000)] {
            fixed[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        let name = wide("Example Co");
        let string = make("CompanyName", &name, (name.len() / 2) as u16, 1, &[]);
        let table = make("040904B0", &[], 0, 1, &[string]);
        let info = make("StringFileInfo", &[], 0, 1, &[table]);
        let version = make("VS_VERSION_INFO", &fixed, 52, 0, &[info]);

        let mut f = vec![0u8; 0x400];
        let put16 = |f: &mut Vec<u8>, at: usize, v: u16| f[at..at + 2].copy_from_slice(&v.to_le_bytes());
        let put32 = |f: &mut Vec<u8>, at: usize, v: u32| f[at..at + 4].copy_from_slice(&v.to_le_bytes());
        f[..2].copy_from_slice(b"MZ");
        put32(&mut f, 0x3C, 0x80);
        f[0x80..0x84].copy_from_slice(b"PE\0\0");
        put16(&mut f, 0x84, 0x8664);
        put16(&mut f, 0x86, 1);
        put16(&mut f, 0x94, 240);
        put16(&mut f, 0x96, 0x2022);
        let opt = 0x98;
        put16(&mut f, opt, 0x20B);
        put16(&mut f, opt + 68, 2);
        put32(&mut f, opt + 108, 16);
        put32(&mut f, opt + 112 + 16, 0x1000);
        let section = opt + 240;
        for (at, v) in [(8, 0x1000u32), (12, 0x1000), (16, 0x1000), (20, 0x400)] {
            put32(&mut f, section + at, v);
        }
        // three directory levels of one entry each, then the data entry
        let mut r = vec![0u8; 0x58 + 16];
        for (dir, id, to) in [(0x00, 16u32, 0x8000_0018u32), (0x18, 1, 0x8000_0030), (0x30, 0x409, 0x48)] {
            put16(&mut r, dir + 14, 1);
            put32(&mut r, dir + 16, id);
            put32(&mut r, dir + 20, to);
        }
        put32(&mut r, 0x48, 0x1000 + 0x68);
        put32(&mut r, 0x4C, version.len() as u32);
        r.extend(version);
        f.extend(r);
        f
    }

    fn value<'a>(d: &'a Details, key: &str) -> &'a str {
        d.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v)
    }

    #[test]
    fn reads_the_version_resource() {
        let d = details(&sample()).unwrap();
        assert_eq!(value(&d, "File version number"), "1.2.3.4");
        assert_eq!(value(&d, "Product version number"), "5.0.0.0");
        assert_eq!(value(&d, "CompanyName"), "Example Co");
        assert_eq!(value(&d, "Processor"), "x64, 64-bit");
        assert_eq!(value(&d, "Type"), "Library (DLL)");
        assert_eq!(value(&d, "Signature"), "None");
    }

    #[test]
    fn damaged_files_never_crash() {
        assert!(details(b"hello").is_err());
        let good = sample();
        for n in 0..good.len() {
            let _ = details(&good[..n]);
        }
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] = 0xFF;
            let _ = details(&bad);
        }
    }

    #[cfg(windows)]
    #[test]
    fn reads_a_real_system_library() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let d = details(&std::fs::read(format!(r"{root}\System32\kernel32.dll")).unwrap()).unwrap();
        assert!(value(&d, "CompanyName").contains("Microsoft"), "{d:?}");
        assert!(value(&d, "File version number").contains('.'));
    }
}
