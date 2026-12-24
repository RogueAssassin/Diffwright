//! Folder Merge, the part with no screen: two folders changed from a common original are combined into a new
//! folder.
//!
//! The three inputs are only ever read, and the output folder has to be empty or missing, so a merge can
//! never overwrite or delete anything. Links and junctions are left out.

use crate::diff::{self, MergeChunk};
use crate::sync::{self, Node};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Text larger than this is not merged line by line.
const MAX_AUTO: u64 = 5 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    Base,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    /// Copy that side's file.
    Take(From),
    /// Write the line-by-line merge of the three texts.
    Merged,
    /// Put nothing in the output: the file was deleted, or the conflict is unresolved.
    Omit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Unchanged,
    FromLeft,
    FromRight,
    Same,
    Deleted,
    AutoMerged,
    Conflict,
    /// A file on one side and a folder on another: left out.
    Clash,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub rel: String,
    pub is_dir: bool,
    /// Base, left, right.
    pub nodes: [Option<Node>; 3],
    /// The path under each root, as spelled there.
    pub rels: [String; 3],
    pub state: State,
    pub choice: Choice,
}

type Tree = BTreeMap<String, (String, Node)>;

/// The merge of three texts, if they merge without conflicts and agree on how a file is written.
pub fn merge_bytes(base: &[u8], left: &[u8], right: &[u8]) -> Option<Vec<u8>> {
    // (byte order mark, Windows line ends, final newline, text)
    fn read(bytes: &[u8]) -> Option<(bool, Option<bool>, bool, &str)> {
        let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
        let text = std::str::from_utf8(if bom { &bytes[3..] } else { bytes }).ok()?;
        if text.contains('\0') {
            return None;
        }
        let (all, win) = (text.matches('\n').count(), text.matches("\r\n").count());
        let crlf = match (all, win) {
            (0, _) => None,
            (_, 0) => Some(false),
            (a, w) if a == w => Some(true),
            _ => return None,
        };
        Some((bom, crlf, text.ends_with('\n'), text))
    }
    let (b, l, r) = (read(base)?, read(left)?, read(right)?);
    if b.0 != l.0 || b.0 != r.0 || b.2 != l.2 || b.2 != r.2 {
        return None;
    }
    let mut ends = [b.1, l.1, r.1].into_iter().flatten();
    let crlf = ends.next().unwrap_or(false);
    if ends.any(|e| e != crlf) {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    for chunk in diff::merge3(&diff::split_lines(b.3), &diff::split_lines(l.3), &diff::split_lines(r.3)) {
        match chunk {
            MergeChunk::Common(x) | MergeChunk::Resolved { lines: x, .. } => lines.extend(x),
            MergeChunk::Conflict { .. } => return None,
        }
    }
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut out = if b.0 { vec![0xEF, 0xBB, 0xBF] } else { Vec::new() };
    out.extend_from_slice(lines.join(eol).as_bytes());
    if b.2 && !lines.is_empty() {
        out.extend_from_slice(eol.as_bytes());
    }
    Some(out)
}

fn auto_merge(paths: &[PathBuf; 3], nodes: &[Option<Node>; 3]) -> Option<Vec<u8>> {
    if nodes.iter().any(|n| n.is_none_or(|n| n.size > MAX_AUTO)) {
        return None;
    }
    merge_bytes(&fs::read(&paths[0]).ok()?, &fs::read(&paths[1]).ok()?, &fs::read(&paths[2]).ok()?)
}

/// Reads the three folders and says what the merge would do with everything in them.
pub fn plan(roots: &[PathBuf; 3]) -> Result<Vec<Item>, String> {
    let mut trees: [Tree; 3] = Default::default();
    for (tree, root) in trees.iter_mut().zip(roots) {
        if !root.is_dir() {
            return Err(format!("Not a folder: {}", root.display()));
        }
        *tree = sync::tree(root)?;
    }
    let keys: BTreeSet<&String> = trees.iter().flat_map(|t| t.keys()).collect();
    let under = |key: &str, root: &str| key.strip_prefix(root).is_some_and(|rest| rest.starts_with('/'));
    let mut skip: Vec<&String> = Vec::new();
    let mut out = Vec::new();
    for key in keys {
        if skip.iter().any(|s| under(key, s)) {
            continue;
        }
        let found: [Option<&(String, Node)>; 3] = [trees[0].get(key), trees[1].get(key), trees[2].get(key)];
        if found.iter().flatten().any(|v| v.1.is_link) {
            skip.push(key);
            continue;
        }
        let nodes = found.map(|f| f.map(|v| v.1));
        let spelled = found[1].or(found[2]).or(found[0]).map(|v| v.0.clone()).unwrap_or_default();
        let rels = found.map(|f| f.map_or_else(|| spelled.clone(), |v| v.0.clone()));
        let dirs = nodes.iter().flatten().filter(|n| n.is_dir).count();
        let clash = dirs > 0 && dirs < nodes.iter().flatten().count();
        let is_dir = dirs > 0 && !clash;
        let (b, l, r) = (nodes[0].is_some(), nodes[1].is_some(), nodes[2].is_some());
        let paths = [0, 1, 2].map(|i| roots[i].join(&rels[i]));
        let (state, choice) = if clash {
            skip.push(key);
            (State::Clash, Choice::Omit)
        } else if is_dir {
            // a folder stays unless a side removed it and the other left it as it was
            if (l && r) || (!b && (l || r)) {
                (State::Unchanged, Choice::Take(if l { From::Left } else { From::Right }))
            } else {
                (State::Deleted, Choice::Omit)
            }
        } else {
            let same = |x: usize, y: usize| -> Result<bool, String> {
                match (nodes[x], nodes[y]) {
                    (None, None) => Ok(true),
                    (Some(a), Some(c)) if a.size == c.size => sync::same_contents(&paths[x], &paths[y]).map_err(|e| format!("Cannot compare {spelled}: {e}")),
                    _ => Ok(false),
                }
            };
            if same(1, 2)? {
                if !l {
                    (State::Deleted, Choice::Omit)
                } else if same(0, 1)? {
                    (State::Unchanged, Choice::Take(From::Left))
                } else {
                    (State::Same, Choice::Take(From::Left))
                }
            } else if same(0, 1)? {
                if r { (State::FromRight, Choice::Take(From::Right)) } else { (State::Deleted, Choice::Omit) }
            } else if same(0, 2)? {
                if l { (State::FromLeft, Choice::Take(From::Left)) } else { (State::Deleted, Choice::Omit) }
            } else if auto_merge(&paths, &nodes).is_some() {
                (State::AutoMerged, Choice::Merged)
            } else {
                (State::Conflict, Choice::Omit)
            }
        };
        out.push(Item { rel: spelled, is_dir, nodes, rels, state, choice });
    }
    Ok(out)
}

/// Why `output` cannot take a merge, if it cannot.
fn check_output(roots: &[PathBuf; 3], output: &Path) -> Result<(), String> {
    if roots.iter().any(|r| crate::foldercmp::overlaps(r, output)) {
        return Err("The output folder must not be one of the three folders, or inside or around one".into());
    }
    match fs::read_dir(output) {
        Ok(mut entries) => match entries.next() {
            None => Ok(()),
            Some(_) => Err("The output folder is not empty".into()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot use the output folder: {e}")),
    }
}

#[derive(Default, Debug)]
pub struct Report {
    pub written: usize,
    pub problems: Vec<String>,
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    fs::File::options().write(true).create_new(true).open(path)?.write_all(bytes)
}

/// Writes the merged folder.
pub fn run(roots: &[PathBuf; 3], output: &Path, items: &[Item]) -> Result<Report, String> {
    check_output(roots, output)?;
    fs::create_dir_all(output).map_err(|e| format!("Cannot create the output folder: {e}"))?;
    let mut report = Report::default();
    for item in items {
        let paths = [0, 1, 2].map(|i| roots[i].join(&item.rels[i]));
        let to = output.join(&item.rel);
        let result: Result<bool, String> = (|| {
            let side = |f: From| match f {
                From::Base => 0,
                From::Left => 1,
                From::Right => 2,
            };
            let changed = || "changed since the preview, so it was left out".to_string();
            match item.choice {
                Choice::Omit => Ok(false),
                _ if item.is_dir => fs::create_dir_all(&to).map(|_| false).map_err(|e| e.to_string()),
                Choice::Take(f) => {
                    let i = side(f);
                    // choosing a side that deleted the file means leaving it out
                    let Some(seen) = item.nodes[i] else { return Ok(false) };
                    if !sync::unchanged(&paths[i], Some(seen)) {
                        return Err(changed());
                    }
                    if to.exists() {
                        return Err("two names differ only in upper and lower case".into());
                    }
                    sync::replace(&paths[i], &to).map(|_| true).map_err(|e| e.to_string())
                }
                Choice::Merged => {
                    if (0..3).any(|i| !sync::unchanged(&paths[i], item.nodes[i])) {
                        return Err(changed());
                    }
                    let bytes = auto_merge(&paths, &item.nodes).ok_or_else(changed)?;
                    if let Some(p) = to.parent() {
                        fs::create_dir_all(p).map_err(|e| e.to_string())?;
                    }
                    write_new(&to, &bytes).map(|_| true).map_err(|e| e.to_string())
                }
            }
        })();
        match result {
            Ok(true) => report.written += 1,
            Ok(false) => {}
            Err(e) => report.problems.push(format!("{}: {e}", item.rel)),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_merge_only_when_it_is_safe() {
        let base = b"a\r\nb\r\nc\r\nd\r\n";
        assert_eq!(merge_bytes(base, b"A\r\nb\r\nc\r\nd\r\n", b"a\r\nb\r\nc\r\nD\r\n").unwrap(), b"A\r\nb\r\nc\r\nD\r\n");
        assert!(merge_bytes(base, b"X\r\nb\r\nc\r\nd\r\n", b"Y\r\nb\r\nc\r\nd\r\n").is_none(), "conflict");
        assert!(merge_bytes(b"a\nb\n", b"a\r\nb\r\n", b"a\nb\n").is_none(), "line ends differ");
        assert!(merge_bytes(b"a\n", b"a", b"a\n").is_none(), "final newline differs");
        assert!(merge_bytes(b"\0", b"1\0", b"2\0").is_none(), "binary");
    }

    #[test]
    fn merges_into_a_new_folder_and_only_there() {
        let root = std::env::temp_dir().join(format!("diffwright-fmerge-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let roots = [root.join("base"), root.join("left"), root.join("right")];
        let put = |i: usize, rel: &str, text: &str| {
            let p = roots[i].join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        for i in 0..3 {
            put(i, "same.txt", "s\n");
        }
        put(0, "d/both.txt", "a\nb\nc\nd\n");
        put(1, "d/both.txt", "A\nb\nc\nd\n");
        put(2, "d/both.txt", "a\nb\nc\nD\n");
        put(0, "gone.txt", "bye\n");
        put(2, "gone.txt", "bye\n");
        put(0, "fight.txt", "0\n");
        put(1, "fight.txt", "1\n");
        put(2, "fight.txt", "2\n");
        put(2, "new.txt", "n\n");

        let mut items = plan(&roots).unwrap();
        let state = |items: &[Item], rel: &str| items.iter().find(|i| i.rel == rel).unwrap().state;
        assert_eq!(state(&items, "d/both.txt"), State::AutoMerged);
        assert_eq!(state(&items, "gone.txt"), State::Deleted);
        assert_eq!(state(&items, "fight.txt"), State::Conflict);
        assert_eq!(state(&items, "new.txt"), State::FromRight);

        assert!(run(&roots, &roots[1], &items).is_err());
        assert!(run(&roots, &root, &items).is_err());
        let out = root.join("out");
        items.iter_mut().find(|i| i.rel == "fight.txt").unwrap().choice = Choice::Take(From::Right);
        let report = run(&roots, &out, &items).unwrap();
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        let read = |rel: &str| fs::read_to_string(out.join(rel)).unwrap();
        assert_eq!((read("d/both.txt"), read("fight.txt"), read("new.txt"), read("same.txt")), ("A\nb\nc\nD\n".into(), "2\n".into(), "n\n".into(), "s\n".into()));
        assert!(!out.join("gone.txt").exists());
        // the inputs are as they were, and a second run refuses the filled folder
        assert_eq!(fs::read_to_string(roots[1].join("fight.txt")).unwrap(), "1\n");
        assert!(run(&roots, &out, &items).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
