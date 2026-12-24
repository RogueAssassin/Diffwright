//! Built-in sample content for "Try a sample" and for self-checks.

pub const BASE_CODE: &str = "\
fn main() {
    let name = \"world\";
    println!(\"Hello, {}!\", name);
    let total = add(2, 3);
    println!(\"total = {}\", total);
}

fn add(a: i32, b: i32) -> i32 {
    a + b
}

// helpers
fn square(x: i32) -> i32 {
    x * x
}
";

pub const LEFT_CODE: &str = "\
use std::env;

fn main() {
    let name = env::args().nth(1).unwrap_or(\"world\".into());
    println!(\"Hello, {}!\", name);
    let total = add(2, 3);
    println!(\"total = {}\", total);
}

fn add(a: i32, b: i32) -> i32 {
    a + b
}

// helpers
fn square(x: i32) -> i32 {
    x * x
}
";

pub const RIGHT_CODE: &str = "\
fn main() {
    let name = \"world\";
    println!(\"Hello, {}!\", name);
    let total = add(2, 30);
    println!(\"The total is {}\", total);
}

/// Adds two numbers.
fn add(a: i64, b: i64) -> i64 {
    a + b
}

// helpers
fn square(x: i32) -> i32 {
    x * x
}

fn cube(x: i32) -> i32 {
    x * x * x
}
";

pub const MERGE_RIGHT: &str = "\
fn main() {
    let name = \"world\";
    println!(\"Hello, {}!\", name);
    let total = add(2, 30);
    println!(\"total = {}\", total);
}

fn add(a: i32, b: i32) -> i32 {
    a + b
}

// helpers
fn square(x: i32) -> i32 {
    x * x
}

fn cube(x: i32) -> i32 {
    x * x * x
}
";

/// Create two small sample folder trees in the temp directory.
pub fn make_folders() -> (String, String) {
    let root = std::env::temp_dir().join("diffwright-sample");
    let l = root.join("left");
    let r = root.join("right");
    let _ = std::fs::remove_dir_all(&root);
    let w = |p: std::path::PathBuf, s: &str| {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, s);
    };
    w(l.join("README.md"), "# Project\nHello\n");
    w(r.join("README.md"), "# Project\nHello\n");
    w(l.join("src/main.rs"), BASE_CODE);
    w(r.join("src/main.rs"), RIGHT_CODE);
    w(l.join("src/lib.rs"), "pub fn add(a: i32, b: i32) -> i32 { a + b }\n");
    w(r.join("src/util.rs"), "pub fn clamp(x: i32) -> i32 { x.max(0) }\n");
    w(l.join("notes/todo.txt"), "write tests\nship it\n");
    w(l.join("notes/old.txt"), "to be removed\n");
    w(r.join("docs/guide.md"), "# Guide\n");
    (l.to_string_lossy().into_owned(), r.to_string_lossy().into_owned())
}

/// An original folder and two changed copies of it, for the Folder Merge sample.
pub fn make_merge_folders() -> [String; 3] {
    let root = std::env::temp_dir().join("diffwright-sample-merge");
    let _ = std::fs::remove_dir_all(&root);
    let dirs = ["original", "left", "right"].map(|n| root.join(n));
    let w = |i: usize, rel: &str, s: &str| {
        let p = dirs[i].join(rel);
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, s);
    };
    for i in 0..3 {
        w(i, "README.md", "# Project\n");
    }
    w(0, "src/main.rs", BASE_CODE);
    w(1, "src/main.rs", LEFT_CODE);
    w(2, "src/main.rs", MERGE_RIGHT);
    w(0, "notes/plan.txt", "one\ntwo\nthree\nfour\n");
    w(1, "notes/plan.txt", "ONE\ntwo\nthree\nfour\n");
    w(2, "notes/plan.txt", "one\ntwo\nthree\nFOUR\n");
    w(0, "settings.ini", "size=1\n");
    w(1, "settings.ini", "size=2\n");
    w(2, "settings.ini", "size=1\n");
    w(0, "version.txt", "1.0\n");
    w(1, "version.txt", "1.1\n");
    w(2, "version.txt", "2.0\n");
    w(0, "old.txt", "unused\n");
    w(1, "old.txt", "unused\n");
    w(2, "docs/guide.md", "# Guide\n");
    dirs.map(|d| d.to_string_lossy().into_owned())
}

/// Made-up details of two builds of a library, for the Version Compare sample.
pub fn version_pair() -> (crate::version::Details, crate::version::Details) {
    let build = |version: &str, stamp: &str, size: &str| {
        [("File version number", version), ("Product version number", version), ("CompanyName", "Example Co"), ("FileDescription", "Sample library"), ("OriginalFilename", "sample.dll"), ("Processor", "x64, 64-bit"), ("Type", "Library (DLL)"), ("Header time stamp (UTC)", stamp), ("Size in bytes", size)]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .to_vec()
    };
    (build("1.4.0.0", "2026-03-02 09:15", "182272"), build("1.5.0.0", "2026-06-18 16:40", "190464"))
}

/// Made-up tags of one song ripped twice, for the Media Compare sample.
pub fn media_pair() -> (crate::version::Details, crate::version::Details) {
    let rip = |title: &str, year: &str, format: &str, rate: &str, size: &str| {
        [("Track title", title), ("Track artist", "Example Band"), ("Album title", "Sample Album"), ("Year", year), ("Format", format), ("Length", "3:41.200"), ("Bit rate", rate), ("Sample rate", "44100 Hz"), ("Channels", "2"), ("Size in bytes", size)]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .to_vec()
    };
    (rip("Morning Light", "2024", "Mpeg", "192 kbps", "5308416"), rip("Morning Light (Remastered)", "2026", "Flac", "914 kbps", "25272320"))
}

/// Two made-up registry exports, for the Registry Compare sample.
pub const REG_LEFT: &str = "Windows Registry Editor Version 5.00\n\n[HKEY_CURRENT_USER\\Software\\Example App]\n\"InstallDir\"=\"C:\\\\Program Files\\\\Example\"\n\"Version\"=\"1.4\"\n\"AutoUpdate\"=dword:00000001\n\n[HKEY_CURRENT_USER\\Software\\Example App\\Window]\n\"Width\"=dword:00000400\n\"Height\"=dword:00000300\n";
pub const REG_RIGHT: &str = "Windows Registry Editor Version 5.00\n\n[HKEY_CURRENT_USER\\Software\\Example App]\n\"InstallDir\"=\"C:\\\\Program Files\\\\Example\"\n\"Version\"=\"1.5\"\n\"AutoUpdate\"=dword:00000000\n\"Theme\"=\"dark\"\n\n[HKEY_CURRENT_USER\\Software\\Example App\\Recent]\n\"File1\"=\"report.txt\"\n";

pub fn hex_pair() -> (Vec<u8>, Vec<u8>) {
    let a: Vec<u8> = (0..600u32).map(|i| ((i * 7 + 3) % 251) as u8).collect();
    let mut b = a.clone();
    for i in [17usize, 18, 19, 200, 201, 450] {
        b[i] ^= 0x5A;
    }
    b.extend_from_slice(b"extra tail bytes");
    (a, b)
}

pub fn image_pair() -> (image::RgbaImage, image::RgbaImage) {
    let (w, h) = (320u32, 200u32);
    let mk = |shift: i32| {
        image::RgbaImage::from_fn(w, h, |x, y| {
            let r = (x * 255 / w) as u8;
            let g = (y * 255 / h) as u8;
            let mut px = image::Rgba([r, g, 160, 255]);
            let dx = x as i32 - (160 + shift);
            let dy = y as i32 - 100;
            if dx * dx + dy * dy < 40 * 40 {
                px = image::Rgba([250, 220, 60, 255]);
            }
            px
        })
    };
    (mk(0), mk(35))
}

pub const LEFT_TABLE: &str = "\
id,name,city,plan,seats,monthly
101,Aroha Ltd,Auckland,Team,12,240.00
102,Birch & Co,Perth,Solo,1,19.00
103,Cobalt Works,Hobart,Team,8,160.00
104,Delta Foods,Darwin,Business,40,1200.00
105,Ember Studio,Perth,Solo,1,19.00
106,Fjord Labs,Wellington,Team,15,300.00
";

pub const RIGHT_TABLE: &str = "\
id,name,city,plan,seats,monthly,region
101,Aroha Ltd,Auckland,Team,14,280.00,NZ
102,Birch & Co,Perth,Team,3,60.00,AU
104,Delta Foods,Darwin,Business,40,1200.00,AU
105,Ember Studio,Perth,Solo,1,19.00,AU
107,Granite Press,Adelaide,Solo,1,19.00,AU
106,Fjord Labs,Wellington,Team,15,300.00,NZ
";
