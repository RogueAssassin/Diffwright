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
