//! Folder Sync, the part with no screen: scan two trees, decide what each mode would do, then do it.
//!
//! The rules that keep it safe:
//! * A folder that cannot be read stops the scan, as an unread folder looks empty and a mirror would delete
//!   its counterpart.
//! * Links and junctions are never followed, copied or deleted, nor is anything that sits opposite one.
//! * A file that changed since the preview is left alone.
//! * With backups on, whatever is replaced or deleted is copied away first; if that fails it is not touched.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Copy orphans both ways and the newer of two differing files over the older. Deletes nothing.
    UpdateBoth,
    UpdateRight,
    UpdateLeft,
    /// Make the right folder a copy of the left, deleting what the left does not have.
    MirrorRight,
    MirrorLeft,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::UpdateBoth, Mode::UpdateRight, Mode::UpdateLeft, Mode::MirrorRight, Mode::MirrorLeft];

    pub fn name(self) -> &'static str {
        match self {
            Mode::UpdateBoth => "Update both",
            Mode::UpdateRight => "Update right",
            Mode::UpdateLeft => "Update left",
            Mode::MirrorRight => "Mirror to right",
            Mode::MirrorLeft => "Mirror to left",
        }
    }

    pub fn explain(self) -> &'static str {
        match self {
            Mode::UpdateBoth => "Copies what is missing on either side and the newer of two different files. Deletes nothing.",
            Mode::UpdateRight => "Copies new and newer files from left to right. Deletes nothing.",
            Mode::UpdateLeft => "Copies new and newer files from right to left. Deletes nothing.",
            Mode::MirrorRight => "Makes the right folder match the left. Files only on the right are DELETED.",
            Mode::MirrorLeft => "Makes the left folder match the right. Files only on the left are DELETED.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Node {
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
    pub mtime: Option<SystemTime>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    CopyRight,
    CopyLeft,
    DeleteRight,
    DeleteLeft,
    /// Different, but the mode cannot say which side wins.
    Conflict,
}

#[derive(Clone, Debug)]
pub struct Item {
    /// Path under each root, with `/` between parts.
    pub lrel: String,
    pub rrel: String,
    pub left: Option<Node>,
    pub right: Option<Node>,
    pub act: Act,
}

/// Both trees as they were at the last scan, keyed so that names match the way the file system matches them.
#[derive(Default)]
pub struct Trees {
    left: BTreeMap<String, (String, Node)>,
    right: BTreeMap<String, (String, Node)>,
    /// Keys of files present on both sides whose contents match.
    same: std::collections::BTreeSet<String>,
}

fn key_of(rel: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) { rel.to_lowercase() } else { rel.to_string() }
}

fn node_of(path: &Path) -> std::io::Result<Node> {
    Ok(node_from(&fs::symlink_metadata(path)?))
}

/// The same from metadata already in hand. It must not have followed a link.
fn node_from(m: &fs::Metadata) -> Node {
    // on Windows this covers junctions as well as symbolic links
    let is_link = m.file_type().is_symlink();
    let is_dir = m.is_dir() && !is_link;
    Node { is_dir, is_link, size: if is_dir { 0 } else { m.len() }, mtime: m.modified().ok() }
}

fn scan_into(root: &Path, rel: &str, out: &mut BTreeMap<String, (String, Node)>) -> Result<(), String> {
    let dir = if rel.is_empty() { root.to_path_buf() } else { root.join(rel) };
    let fail = |e: std::io::Error| format!("Cannot read {}: {e}", dir.display());
    for entry in fs::read_dir(&dir).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            return Err(format!("A name in {} cannot be read", dir.display()));
        };
        let child = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        // from the listing, which on Windows saves opening every file; links are not followed
        let node = node_from(&entry.metadata().map_err(fail)?);
        if out.insert(key_of(&child), (child.clone(), node)).is_some() {
            return Err(format!("Two names in {} differ only in upper and lower case", dir.display()));
        }
        if node.is_dir {
            scan_into(root, &child, out)?;
        }
    }
    Ok(())
}

pub(crate) fn same_contents(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut fa, mut fb) = (fs::File::open(a)?, fs::File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let n = fa.read(&mut ba)?;
        if n == 0 {
            return Ok(fb.read(&mut bb)? == 0);
        }
        if fb.read_exact(&mut bb[..n]).is_err() || ba[..n] != bb[..n] {
            return Ok(false);
        }
    }
}

/// Two seconds of slack, the resolution of FAT and many network shares.
fn times_close(a: Option<SystemTime>, b: Option<SystemTime>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x.duration_since(y).unwrap_or_else(|e| e.duration()).as_secs() <= 2,
        _ => false,
    }
}

/// Everything under one folder, keyed the way the file system matches names.
pub(crate) fn tree(root: &Path) -> Result<BTreeMap<String, (String, Node)>, String> {
    let mut out = BTreeMap::new();
    scan_into(root, "", &mut out)?;
    Ok(out)
}

/// Reads both folders. With `contents`, files of equal size are compared byte by byte instead of by time.
pub fn scan(left: &Path, right: &Path, contents: bool) -> Result<Trees, String> {
    for p in [left, right] {
        if !p.is_dir() {
            return Err(format!("Not a folder: {}", p.display()));
        }
    }
    if crate::foldercmp::overlaps(left, right) {
        return Err("The two folders are the same, or one is inside the other".into());
    }
    let mut t = Trees::default();
    scan_into(left, "", &mut t.left)?;
    scan_into(right, "", &mut t.right)?;
    // files of one size on both sides: the only ones that can match
    let pairs: Vec<_> = t
        .left
        .iter()
        .filter_map(|(key, (lrel, l))| {
            let (rrel, r) = t.right.get(key)?;
            (!l.is_dir && !r.is_dir && !l.is_link && !r.is_link && l.size == r.size).then_some((key, lrel, rrel, l, r))
        })
        .collect();
    let same: Vec<Result<bool, String>> = if contents {
        crate::foldercmp::read_together(&pairs, |(_, lrel, rrel, ..)| same_contents(&left.join(lrel), &right.join(rrel)).map_err(|e| format!("Cannot compare {lrel}: {e}")))
    } else {
        pairs.iter().map(|(.., l, r)| Ok(times_close(l.mtime, r.mtime))).collect()
    };
    for ((key, ..), same) in pairs.iter().zip(same) {
        if same? {
            t.same.insert((*key).clone());
        }
    }
    Ok(t)
}

fn decide(mode: Mode, l: Option<&Node>, r: Option<&Node>) -> Option<Act> {
    use Act::*;
    use Mode::*;
    match (l, r) {
        (Some(_), None) => match mode {
            UpdateBoth | UpdateRight | MirrorRight => Some(CopyRight),
            MirrorLeft => Some(DeleteLeft),
            UpdateLeft => None,
        },
        (None, Some(_)) => match mode {
            UpdateBoth | UpdateLeft | MirrorLeft => Some(CopyLeft),
            MirrorRight => Some(DeleteRight),
            UpdateRight => None,
        },
        (Some(l), Some(r)) => {
            if l.is_dir != r.is_dir {
                return Some(Conflict);
            }
            let newer_left = match (l.mtime, r.mtime) {
                (Some(a), Some(b)) if !times_close(l.mtime, r.mtime) => Some(a > b),
                _ => None,
            };
            match mode {
                MirrorRight => Some(CopyRight),
                MirrorLeft => Some(CopyLeft),
                UpdateBoth => Some(match newer_left {
                    Some(true) => CopyRight,
                    Some(false) => CopyLeft,
                    None => Conflict,
                }),
                UpdateRight => match newer_left {
                    Some(true) => Some(CopyRight),
                    Some(false) => None,
                    None => Some(Conflict),
                },
                UpdateLeft => match newer_left {
                    Some(false) => Some(CopyLeft),
                    Some(true) => None,
                    None => Some(Conflict),
                },
            }
        }
        (None, None) => None,
    }
}

/// What `mode` would do to the scanned folders, in path order.
pub fn plan(t: &Trees, mode: Mode) -> Vec<Item> {
    let mut keys: Vec<&String> = t.left.keys().chain(t.right.keys()).collect();
    keys.sort();
    keys.dedup();
    // nothing at or under a link, on either side, is touched
    let links: Vec<&String> = t.left.iter().chain(&t.right).filter(|(_, v)| v.1.is_link).map(|(k, _)| k).collect();
    // nor is anything under a file that sits opposite a folder
    let clashes: Vec<&String> = t.left.iter().filter(|(k, v)| t.right.get(*k).is_some_and(|r| r.1.is_dir != v.1.is_dir)).map(|(k, _)| k).collect();
    let under = |key: &str, root: &str| key.strip_prefix(root).is_some_and(|rest| rest.starts_with('/'));
    let mut out = Vec::new();
    for key in keys {
        if links.iter().any(|l| *l == key || under(key, l)) || clashes.iter().any(|c| under(key, c)) || t.same.contains(key) {
            continue;
        }
        let (l, r) = (t.left.get(key), t.right.get(key));
        // a folder on both sides is nothing to do by itself
        if matches!((l, r), (Some(a), Some(b)) if a.1.is_dir && b.1.is_dir) {
            continue;
        }
        let Some(act) = decide(mode, l.map(|v| &v.1), r.map(|v| &v.1)) else { continue };
        let lrel = l.or(r).map(|v| v.0.clone()).unwrap_or_default();
        let rrel = r.or(l).map(|v| v.0.clone()).unwrap_or_default();
        out.push(Item { lrel, rrel, left: l.map(|v| v.1), right: r.map(|v| v.1), act });
    }
    out
}

#[derive(Default, Debug)]
pub struct Report {
    pub copied: usize,
    pub deleted: usize,
    pub problems: Vec<String>,
}

/// Still what the preview showed: absent stays absent, a file keeps its size and time.
pub(crate) fn unchanged(path: &Path, seen: Option<Node>) -> bool {
    match (node_of(path), seen) {
        (Err(e), None) => e.kind() == std::io::ErrorKind::NotFound,
        (Ok(now), Some(then)) => now.is_dir == then.is_dir && now.is_link == then.is_link && (now.is_dir || (now.size == then.size && now.mtime == then.mtime)),
        _ => false,
    }
}

fn back_up(file: &Path, backup: Option<&Path>, side: &str, rel: &str) -> std::io::Result<()> {
    let Some(dir) = backup else { return Ok(()) };
    let to = dir.join(side).join(rel);
    if let Some(p) = to.parent() {
        fs::create_dir_all(p)?;
    }
    fs::copy(file, to).map(drop)
}

/// Copies through a temporary file beside the target, so a failed copy leaves the old file whole.
pub(crate) fn replace(src: &Path, dst: &Path) -> std::io::Result<()> {
    let parent = dst.parent().ok_or_else(|| std::io::Error::other("no parent folder"))?;
    fs::create_dir_all(parent)?;
    let mut name = dst.file_name().ok_or_else(|| std::io::Error::other("no file name"))?.to_os_string();
    name.push(".dwtmp");
    let tmp = parent.join(name);
    let done = fs::copy(src, &tmp).and_then(|_| {
        // keep the source's time, or the next preview would see the copy as newer
        if let Ok(time) = fs::metadata(src).and_then(|m| m.modified()) {
            if let Ok(f) = fs::File::options().write(true).open(&tmp) {
                f.set_modified(time)?;
            }
        }
        fs::rename(&tmp, dst)
    });
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// Does what the items say. Copies run first, then file deletions, then emptied folders, deepest first.
pub fn run(left: &Path, right: &Path, items: &[Item], backup: Option<&Path>) -> Report {
    let mut report = Report::default();
    if let Some(b) = backup {
        if crate::foldercmp::overlaps(b, left) || crate::foldercmp::overlaps(b, right) {
            report.problems.push("The backup folder is inside a folder being synced: nothing was changed".into());
            return report;
        }
    }
    let order = |i: &&Item| match i.act {
        Act::CopyRight | Act::CopyLeft => (0, 0),
        Act::DeleteRight | Act::DeleteLeft => {
            let is_dir = i.left.or(i.right).is_some_and(|n| n.is_dir);
            if is_dir { (2, usize::MAX - i.lrel.len()) } else { (1, 0) }
        }
        Act::Conflict => (3, 0),
    };
    let mut todo: Vec<&Item> = items.iter().filter(|i| i.act != Act::Conflict).collect();
    todo.sort_by_key(order);
    for item in todo {
        let (l, r) = (left.join(&item.lrel), right.join(&item.rrel));
        let result: Result<bool, String> = (|| {
            let changed = || "changed since the preview, so it was left alone".to_string();
            match item.act {
                Act::CopyRight | Act::CopyLeft => {
                    let to_right = item.act == Act::CopyRight;
                    let (src, dst, src_seen, dst_seen) = if to_right { (&l, &r, item.left, item.right) } else { (&r, &l, item.right, item.left) };
                    if !unchanged(src, src_seen) || !unchanged(dst, dst_seen) {
                        return Err(changed());
                    }
                    if src_seen.is_some_and(|n| n.is_dir) {
                        fs::create_dir_all(dst).map_err(|e| e.to_string())?;
                        return Ok(false);
                    }
                    if dst_seen.is_some() {
                        let (side, rel) = if to_right { ("right", &item.rrel) } else { ("left", &item.lrel) };
                        back_up(dst, backup, side, rel).map_err(|e| format!("could not back up, so it was left alone: {e}"))?;
                    }
                    replace(src, dst).map_err(|e| e.to_string())?;
                    Ok(true)
                }
                _ => {
                    let on_right = item.act == Act::DeleteRight;
                    let (path, seen, side, rel) = if on_right { (&r, item.right, "right", &item.rrel) } else { (&l, item.left, "left", &item.lrel) };
                    // and the file must still be missing on the side being mirrored
                    let other = if on_right { &l } else { &r };
                    if !unchanged(path, seen) || !unchanged(other, None) {
                        return Err(changed());
                    }
                    if seen.is_some_and(|n| n.is_dir) {
                        // only ever removes an empty folder
                        fs::remove_dir(path).map_err(|e| e.to_string())?;
                        return Ok(false);
                    }
                    back_up(path, backup, side, rel).map_err(|e| format!("could not back up, so it was left alone: {e}"))?;
                    fs::remove_file(path).map_err(|e| e.to_string())?;
                    Ok(true)
                }
            }
        })();
        match result {
            Ok(true) if matches!(item.act, Act::CopyRight | Act::CopyLeft) => report.copied += 1,
            Ok(true) => report.deleted += 1,
            Ok(false) => {}
            Err(e) => report.problems.push(format!("{}: {e}", item.lrel)),
        }
    }
    report
}

/// Makes the folder for this run's backups, under the backup folder chosen in Options.
/// Each run gets its own, even two in the same second.
pub fn backup_dir(chosen: &str) -> Option<PathBuf> {
    let root = crate::backup::root(chosen)?;
    fs::create_dir_all(&root).ok()?;
    let stamp = crate::settings::now_secs();
    let mut n = 1;
    loop {
        let dir = root.join(if n == 1 { format!("sync-{stamp}") } else { format!("sync-{stamp}-{n}") });
        match fs::create_dir(&dir) {
            Ok(()) => return Some(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn put(root: &Path, rel: &str, text: &str, age: u64) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
    }

    fn folders(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("diffwright-sync-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (l, r) = (root.join("l"), root.join("r"));
        fs::create_dir_all(&l).unwrap();
        fs::create_dir_all(&r).unwrap();
        (root, l, r)
    }

    fn acts(t: &Trees, mode: Mode) -> Vec<(String, Act)> {
        plan(t, mode).into_iter().map(|i| (i.lrel, i.act)).collect()
    }

    #[test]
    fn two_runs_in_one_second_keep_separate_backups() {
        let (root, _, _) = folders("stamp");
        let chosen = root.join("store").display().to_string();
        let (a, b) = (backup_dir(&chosen).unwrap(), backup_dir(&chosen).unwrap());
        assert!(a != b && a.is_dir() && b.is_dir());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn each_mode_plans_the_right_actions() {
        let (root, l, r) = folders("plan");
        put(&l, "only_l.txt", "a", 100);
        put(&r, "only_r.txt", "b", 100);
        put(&l, "newer_l.txt", "new!", 10);
        put(&r, "newer_l.txt", "old", 500);
        put(&l, "same.txt", "s", 100);
        put(&r, "same.txt", "s", 100);
        let t = scan(&l, &r, true).unwrap();
        let s = |v: &str| v.to_string();
        assert_eq!(acts(&t, Mode::UpdateBoth), [(s("newer_l.txt"), Act::CopyRight), (s("only_l.txt"), Act::CopyRight), (s("only_r.txt"), Act::CopyLeft)]);
        assert_eq!(acts(&t, Mode::UpdateLeft), [(s("only_r.txt"), Act::CopyLeft)]);
        assert_eq!(acts(&t, Mode::MirrorRight), [(s("newer_l.txt"), Act::CopyRight), (s("only_l.txt"), Act::CopyRight), (s("only_r.txt"), Act::DeleteRight)]);
        assert!(scan(&l, &l.join("."), false).is_err());
        assert!(scan(&l, &root, false).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mirroring_copies_deletes_and_backs_up() {
        let (root, l, r) = folders("run");
        put(&l, "keep/a.txt", "new", 10);
        put(&r, "keep/a.txt", "older", 500);
        put(&r, "gone/deep/b.txt", "bye", 100);
        fs::create_dir_all(l.join("empty")).unwrap();
        let t = scan(&l, &r, false).unwrap();
        let items = plan(&t, Mode::MirrorRight);
        let backup = root.join("backup");
        let report = run(&l, &r, &items, Some(&backup));
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert_eq!((report.copied, report.deleted), (1, 1));
        assert_eq!(fs::read_to_string(r.join("keep/a.txt")).unwrap(), "new");
        assert!(!r.join("gone").exists() && r.join("empty").is_dir());
        assert_eq!(fs::read_to_string(backup.join("right/keep/a.txt")).unwrap(), "older");
        assert_eq!(fs::read_to_string(backup.join("right/gone/deep/b.txt")).unwrap(), "bye");
        // nothing is left to do
        assert!(plan(&scan(&l, &r, false).unwrap(), Mode::MirrorRight).is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_file_changed_after_the_preview_is_left_alone() {
        let (root, l, r) = folders("stale");
        put(&r, "b.txt", "bye", 100);
        let items = plan(&scan(&l, &r, false).unwrap(), Mode::MirrorRight);
        put(&r, "b.txt", "edited since", 1);
        let report = run(&l, &r, &items, None);
        assert_eq!((report.deleted, report.problems.len()), (0, 1));
        assert!(r.join("b.txt").exists());
        // a backup folder inside a synced folder stops everything
        let report = run(&l, &r, &items, Some(&r.join("bak")));
        assert_eq!(report.problems.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_file_opposite_a_folder_is_a_conflict() {
        let (root, l, r) = folders("clash");
        put(&l, "x", "file", 100);
        put(&r, "x/inside.txt", "keep me", 100);
        let t = scan(&l, &r, false).unwrap();
        assert_eq!(acts(&t, Mode::MirrorRight), [("x".to_string(), Act::Conflict)]);
        fs::remove_dir_all(root).unwrap();
    }
}
