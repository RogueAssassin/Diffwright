//! Folder comparison: recursive scan in the background, filters, copy and delete.

use crate::chrome;
use crate::util;
use crate::{Action, Cmd, Env, Info, Kind};
use eframe::egui::{self, Align2, FontId, Key, Panel, Pos2, Rect, ScrollArea, Sense, TextEdit, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Same,
    Different,
    LeftOnly,
    RightOnly,
}

#[derive(Clone, Copy, Debug)]
pub struct Meta {
    pub size: u64,
    pub mtime: Option<SystemTime>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub rel: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub l: Option<Meta>,
    pub r: Option<Meta>,
    /// Real paths on each side (names can differ when extensions are aligned).
    pub lpath: Option<PathBuf>,
    pub rpath: Option<PathBuf>,
    pub status: Status,
    /// For differing files: Some(true) when the left copy is newer.
    pub left_newer: Option<bool>,
    /// Index one past the last descendant (for folders).
    pub end: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Differences,
    Same,
    LeftOnly,
    RightOnly,
}

pub struct FolderTab {
    pub left: String,
    pub right: String,
    pub opts: FolderOpts,
    filter: Filter,
    entries: Vec<Entry>,
    collapsed: HashSet<String>,
    selected: Option<usize>,
    rx: Option<Receiver<Result<Vec<Entry>, String>>>,
    status: String,
    pending_delete: Option<(usize, bool)>,
    /// A copy over something that exists, waiting for a yes: (entry, to the right).
    pending_copy: Option<(usize, bool)>,
    ask: crate::settings::Confirm,
    keep: crate::settings::Backups,
    name_filter: String,
    /// The folders of the last scan; copy and delete act on these, not on a half-typed path.
    scanned: [Option<PathBuf>; 2],
    pending: Vec<Cmd>,
}

fn meta_of(p: &Path) -> Option<Meta> {
    let m = fs::metadata(p).ok()?;
    Some(Meta { size: m.len(), mtime: m.modified().ok() })
}

fn same_contents(a: &Path, b: &Path) -> bool {
    let (Ok(mut fa), Ok(mut fb)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let mut ba = vec![0u8; 64 * 1024];
    let mut bb = vec![0u8; 64 * 1024];
    loop {
        let na = fa.read(&mut ba).unwrap_or(0);
        let mut nb = 0;
        // fill bb with exactly na bytes
        while nb < na {
            match fb.read(&mut bb[nb..na]) {
                Ok(0) | Err(_) => break,
                Ok(k) => nb += k,
            }
        }
        if na != nb || ba[..na] != bb[..nb] {
            return false;
        }
        if na == 0 {
            return true;
        }
    }
}

/// A name in a folder, whether it is a folder itself, and its size and date.
type Listed = (String, bool, Option<Meta>);

fn list_dir(p: &Path) -> Vec<Listed> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let kind = e.file_type().ok();
            let is_dir = kind.is_some_and(|t| t.is_dir());
            // the listing already holds size and date (on Windows without opening the file);
            // only a link has to be followed to what it points to
            let meta = if kind.is_some_and(|t| t.is_symlink()) { meta_of(&e.path()) } else { e.metadata().ok().map(|m| Meta { size: m.len(), mtime: m.modified().ok() }) };
            v.push((name, is_dir, meta));
        }
    }
    v
}

/// Rules for deciding whether two files are the same: size, timestamps (with a tolerance in seconds,
/// daylight-saving and time-zone allowances), filename case, and aligning names with different extensions.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct FolderOpts {
    pub use_size: bool,
    pub use_time: bool,
    pub tolerance_secs: u32,
    pub ignore_dst: bool,
    pub ignore_tz: bool,
    pub case_sensitive: bool,
    pub align_ext: bool,
    /// Compare file contents byte by byte instead of the quick tests.
    pub contents: bool,
}

impl Default for FolderOpts {
    fn default() -> Self {
        Self {
            use_size: true,
            use_time: true,
            tolerance_secs: 2,
            ignore_dst: false,
            ignore_tz: false,
            case_sensitive: false,
            align_ext: false,
            contents: false,
        }
    }
}

pub const MAX_TOLERANCE_SECS: u32 = 32767;

/// Checkboxes for the comparison rules; returns true when anything changed.
pub fn rules_ui(ui: &mut egui::Ui, o: &mut FolderOpts) -> bool {
    let mut ch = false;
    ui.label("Quick tests");
    ch |= ui.checkbox(&mut o.use_size, "Compare file size").changed();
    ch |= ui.checkbox(&mut o.use_time, "Compare timestamps").changed();
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ch |= ui
            .add_enabled(
                o.use_time,
                egui::DragValue::new(&mut o.tolerance_secs).range(0..=MAX_TOLERANCE_SECS).suffix(" second tolerance"),
            )
            .changed();
    });
    ch |= ui.add_enabled(o.use_time, egui::Checkbox::new(&mut o.ignore_dst, "Ignore daylight-saving (1 hour) differences")).changed();
    ch |= ui.add_enabled(o.use_time, egui::Checkbox::new(&mut o.ignore_tz, "Ignore timezone differences")).changed();
    ui.separator();
    ch |= ui.checkbox(&mut o.contents, "Compare file contents instead (byte by byte)").changed();
    ui.separator();
    ch |= ui.checkbox(&mut o.case_sensitive, "Compare filename case").changed();
    ch |= ui.checkbox(&mut o.align_ext, "Align filenames with different extensions").changed();
    ch
}

/// Are two modification times "the same" under the options? `d` is the absolute difference in seconds.
fn time_equal(d: u64, o: &FolderOpts) -> bool {
    let tol = o.tolerance_secs as u64;
    if d <= tol {
        return true;
    }
    if o.ignore_dst && d.abs_diff(3600) <= tol {
        return true;
    }
    if o.ignore_tz {
        // whole-hour offsets up to a day
        let m = d % 3600;
        if d <= 24 * 3600 + tol && (m <= tol || 3600 - m <= tol) {
            return true;
        }
    }
    false
}

fn stem_of(name: &str) -> String {
    let p = Path::new(name);
    p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_else(|| name.to_lowercase())
}

type NameEntry = Option<Listed>;

fn pair_names(ln: &[Listed], rn: &[Listed], o: &FolderOpts) -> Vec<(NameEntry, NameEntry)> {
    let key = |n: &str| if o.case_sensitive { n.to_string() } else { n.to_lowercase() };
    // where each name is on the right, so that a folder of many files is not searched once per file
    let mut at: HashMap<String, VecDeque<usize>> = HashMap::new();
    for (j, e) in rn.iter().enumerate() {
        at.entry(key(&e.0)).or_default().push_back(j);
    }
    let mut used = vec![false; rn.len()];
    let mut pairs: Vec<(NameEntry, NameEntry)> = Vec::new();
    for l in ln {
        match at.get_mut(&key(&l.0)).and_then(VecDeque::pop_front) {
            Some(j) => {
                used[j] = true;
                pairs.push((Some(l.clone()), Some(rn[j].clone())));
            }
            None => pairs.push((Some(l.clone()), None)),
        }
    }
    for (j, e) in rn.iter().enumerate() {
        if !used[j] {
            pairs.push((None, Some(e.clone())));
        }
    }
    if o.align_ext {
        let lonly: Vec<usize> = (0..pairs.len()).filter(|&i| pairs[i].1.is_none() && !pairs[i].0.as_ref().unwrap().1).collect();
        let ronly: Vec<usize> = (0..pairs.len()).filter(|&i| pairs[i].0.is_none() && !pairs[i].1.as_ref().unwrap().1).collect();
        let mut drop = vec![false; pairs.len()];
        let mut stems: HashMap<String, VecDeque<usize>> = HashMap::new();
        for &k in &ronly {
            stems.entry(stem_of(&pairs[k].1.as_ref().unwrap().0)).or_default().push_back(k);
        }
        for &i in &lonly {
            let s = stem_of(&pairs[i].0.as_ref().unwrap().0);
            if let Some(k) = stems.get_mut(&s).and_then(VecDeque::pop_front) {
                pairs[i].1 = pairs[k].1.clone();
                drop[k] = true;
            }
        }
        let mut idx = 0;
        pairs.retain(|_| {
            let keep = !drop[idx];
            idx += 1;
            keep
        });
    }
    pairs.sort_by(|a, b| {
        let da = a.0.as_ref().or(a.1.as_ref()).unwrap();
        let db = b.0.as_ref().or(b.1.as_ref()).unwrap();
        let (dira, dirb) = (da.1, db.1);
        dirb.cmp(&dira).then_with(|| da.0.to_lowercase().cmp(&db.0.to_lowercase()))
    });
    pairs
}

fn walk(l: Option<PathBuf>, r: Option<PathBuf>, rel: &str, depth: usize, o: &FolderOpts, out: &mut Vec<Entry>) {
    let ln = l.as_deref().map(list_dir).unwrap_or_default();
    let rn = r.as_deref().map(list_dir).unwrap_or_default();
    for (lf, rf) in pair_names(&ln, &rn, o) {
        let name = lf.as_ref().or(rf.as_ref()).map(|x| x.0.clone()).unwrap();
        let lp = lf.as_ref().and_then(|(n, ..)| l.as_ref().map(|d| d.join(n)));
        let rp = rf.as_ref().and_then(|(n, ..)| r.as_ref().map(|d| d.join(n)));
        let l_dir = lf.as_ref().map(|x| x.1);
        let r_dir = rf.as_ref().map(|x| x.1);
        let relp = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let mismatch = matches!((l_dir, r_dir), (Some(a), Some(b)) if a != b);
        let is_dir = (l_dir.unwrap_or(false) || r_dir.unwrap_or(false)) && !mismatch;
        let idx = out.len();
        let mut e = Entry {
            rel: relp.clone(),
            name: name.clone(),
            depth,
            is_dir,
            l: lf.as_ref().and_then(|x| x.2),
            r: rf.as_ref().and_then(|x| x.2),
            lpath: lp.clone(),
            rpath: rp.clone(),
            status: Status::Same,
            left_newer: None,
            end: idx + 1,
        };
        if e.is_dir {
            if let Some(m) = e.l.as_mut() {
                m.size = 0;
            }
            if let Some(m) = e.r.as_mut() {
                m.size = 0;
            }
            out.push(e);
            let lsub = if l_dir == Some(true) { lp.clone() } else { None };
            let rsub = if r_dir == Some(true) { rp.clone() } else { None };
            walk(lsub, rsub, &relp, depth + 1, o, out);
            let end = out.len();
            let any_diff = out[idx + 1..end].iter().any(|c| !c.is_dir && c.status != Status::Same);
            out[idx].status = match (l_dir.is_some(), r_dir.is_some()) {
                (true, false) => Status::LeftOnly,
                (false, true) => Status::RightOnly,
                _ if any_diff => Status::Different,
                _ => Status::Same,
            };
            out[idx].end = end;
        } else {
            e.status = match (e.l, e.r) {
                (Some(_), None) => Status::LeftOnly,
                (None, Some(_)) => Status::RightOnly,
                (Some(a), Some(b)) => {
                    if mismatch {
                        Status::Different
                    } else if o.contents {
                        // files of one size are read afterwards, several at a time
                        if a.size == b.size { Status::Same } else { Status::Different }
                    } else {
                        let size_ok = !o.use_size || a.size == b.size;
                        let time_ok = !o.use_time
                            || match (a.mtime, b.mtime) {
                                (Some(x), Some(y)) => {
                                    let d = x.duration_since(y).unwrap_or_else(|e| e.duration()).as_secs();
                                    time_equal(d, o)
                                }
                                _ => true,
                            };
                        if size_ok && time_ok { Status::Same } else { Status::Different }
                    }
                }
                (None, None) => Status::Same,
            };
            if e.status == Status::Different {
                note_newer(&mut e);
            }
            out.push(e);
        }
    }
}

fn note_newer(e: &mut Entry) {
    if let (Some(a), Some(b)) = (e.l, e.r) {
        if let (Some(x), Some(y)) = (a.mtime, b.mtime) {
            if x != y {
                e.left_newer = Some(x > y);
            }
        }
    }
}

/// Files read at once when comparing contents. More gains little and makes a hard disk seek.
const READERS: usize = 4;

/// Compares two folder trees: names, sizes and dates first, then contents where that is asked for.
fn scan_all(l: Option<PathBuf>, r: Option<PathBuf>, o: &FolderOpts) -> Vec<Entry> {
    let mut out = Vec::new();
    walk(l, r, "", 0, o, &mut out);
    if o.contents {
        read_contents(&mut out);
    }
    out
}

/// Runs `read` over every item, a few at a time, and gives the answers in the items' order.
pub(crate) fn read_together<T: Sync, R: Send>(items: &[T], read: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, R)> = std::thread::scope(|s| {
        let readers: Vec<_> = (0..READERS.min(items.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut found = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break found };
                        found.push((i, read(item)));
                    }
                })
            })
            .collect();
        readers.into_iter().flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

fn read_contents(out: &mut [Entry]) {
    // what is still "Same" and on both sides has one size and is yet to be read
    let todo: Vec<usize> = (0..out.len()).filter(|&i| !out[i].is_dir && out[i].status == Status::Same && out[i].l.is_some() && out[i].r.is_some()).collect();
    let same = read_together(&todo, |&i| same_contents(out[i].lpath.as_ref().unwrap(), out[i].rpath.as_ref().unwrap()));
    let differ: Vec<usize> = todo.iter().zip(same).filter(|(_, same)| !same).map(|(&i, _)| i).collect();
    for i in differ {
        out[i].status = Status::Different;
        note_newer(&mut out[i]);
    }
    // a folder holding a difference is different; innermost folders come last, so go backwards
    for i in (0..out.len()).rev() {
        if out[i].is_dir && out[i].status == Status::Same && out[i + 1..out[i].end].iter().any(|c| !c.is_dir && c.status != Status::Same) {
            out[i].status = Status::Different;
        }
    }
}

/// Copies a file or folder tree and returns how many links were skipped. Symbolic links and
/// junctions are never followed or copied: following one could loop forever or copy data from
/// outside the folder.
pub(crate) fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<usize> {
    let kind = fs::symlink_metadata(src)?.file_type();
    if kind.is_symlink() {
        return Ok(1);
    }
    if kind.is_dir() {
        fs::create_dir_all(dst)?;
        let mut skipped = 0;
        for e in fs::read_dir(src)? {
            let e = e?;
            let to = dst.join(e.file_name());
            // a link already there is left alone: writing would go through it, outside the folder
            if fs::symlink_metadata(&to).is_ok_and(|m| m.file_type().is_symlink()) {
                skipped += 1;
                continue;
            }
            skipped += copy_recursive(&e.path(), &to)?;
        }
        Ok(skipped)
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst).map(|_| 0)
    }
}

/// True when copying one onto the other would destroy data: the same file, or one inside the other.
pub(crate) fn overlaps(a: &Path, b: &Path) -> bool {
    // the target may not exist yet, so resolve its nearest existing parent
    let real = |p: &Path| {
        p.ancestors()
            .find_map(|d| fs::canonicalize(d).ok().map(|c| c.join(p.strip_prefix(d).unwrap_or(Path::new("")))))
            .unwrap_or_else(|| p.to_path_buf())
    };
    let (a, b) = (real(a), real(b));
    a.starts_with(&b) || b.starts_with(&a)
}

impl FolderTab {
    pub fn new(left: &str, right: &str, opts: FolderOpts) -> Self {
        let mut t = Self {
            left: left.into(),
            right: right.into(),
            opts,
            filter: Filter::All,
            entries: vec![],
            collapsed: HashSet::new(),
            selected: None,
            rx: None,
            status: String::new(),
            pending_delete: None,
            pending_copy: None,
            ask: Default::default(),
            keep: Default::default(),
            name_filter: String::new(),
            scanned: [None, None],
            pending: Vec::new(),
        };
        t.refresh();
        t
    }

    pub fn title(&self) -> String {
        format!("{} ↔ {}", util::file_name(&self.left), util::file_name(&self.right))
    }

    pub fn refresh(&mut self) {
        let (l, r, opts) = (self.left.trim().to_string(), self.right.trim().to_string(), self.opts);
        if l.is_empty() && r.is_empty() {
            self.status = "Choose two folders to compare".into();
            return;
        }
        let lp = (!l.is_empty()).then(|| PathBuf::from(&l));
        let rp = (!r.is_empty()).then(|| PathBuf::from(&r));
        for p in [&lp, &rp].into_iter().flatten() {
            if !p.is_dir() {
                self.status = format!("Not a folder: {}", p.display());
                return;
            }
        }
        self.scanned = [lp.clone(), rp.clone()];
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(Ok(scan_all(lp, rp, &opts)));
        });
        self.rx = Some(rx);
        self.status = "Scanning…".into();
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(v) => {
                        self.entries = v;
                        self.pending_delete = None;
                        self.pending_copy = None;
                        self.status.clear();
                    }
                    Err(e) => self.status = e,
                }
                self.rx = None;
                self.selected = None;
            }
        }
    }

    fn passes(&self, e: &Entry) -> bool {
        match self.filter {
            Filter::All => true,
            Filter::Differences => e.status != Status::Same,
            Filter::Same => e.status == Status::Same,
            Filter::LeftOnly => e.status == Status::LeftOnly,
            Filter::RightOnly => e.status == Status::RightOnly,
        }
    }

    fn visible(&self) -> Vec<usize> {
        let n = self.entries.len();
        let q = self.name_filter.to_lowercase();
        let mut ok = vec![false; n];
        for i in (0..n).rev() {
            let e = &self.entries[i];
            ok[i] = if e.is_dir {
                (i + 1..e.end).any(|j| ok[j] && !self.entries[j].is_dir)
                    || (self.filter == Filter::All && q.is_empty())
            } else {
                self.passes(e) && (q.is_empty() || e.name.to_lowercase().contains(&q))
            };
        }
        let mut out = Vec::new();
        let mut i = 0;
        while i < n {
            if ok[i] {
                out.push(i);
                if self.entries[i].is_dir && self.collapsed.contains(&self.entries[i].rel) {
                    i = self.entries[i].end;
                    continue;
                }
            }
            i += 1;
        }
        out
    }

    fn counts(&self) -> [usize; 4] {
        let mut c = [0; 4];
        for e in self.entries.iter().filter(|e| !e.is_dir) {
            c[match e.status {
                Status::Same => 0,
                Status::Different => 1,
                Status::LeftOnly => 2,
                Status::RightOnly => 3,
            }] += 1;
        }
        c
    }

    /// Where an entry is (or would be) on one side; None when that side has no folder.
    fn path_of(&self, e: &Entry, left: bool) -> Option<PathBuf> {
        if let Some(p) = if left { &e.lpath } else { &e.rpath } {
            return Some(p.clone());
        }
        let mut p = self.scanned[if left { 0 } else { 1 }].clone()?;
        for part in e.rel.split('/') {
            p.push(part);
        }
        Some(p)
    }

    /// Copies an entry across, asking first when that would replace something.
    fn copy_entry(&mut self, idx: usize, to_right: bool) {
        let exists = self.entries.get(idx).and_then(|e| self.path_of(e, !to_right)).is_some_and(|p| p.exists());
        if exists && self.ask.overwrite {
            self.pending_copy = Some((idx, to_right));
        } else {
            self.copy_now(idx, to_right);
        }
    }

    fn copy_now(&mut self, idx: usize, to_right: bool) {
        let Some(e) = self.entries.get(idx).cloned() else { return };
        let (Some(src), Some(dst)) = (self.path_of(&e, to_right), self.path_of(&e, !to_right)) else {
            self.status = "Choose a folder on both sides first".into();
            return;
        };
        if !src.exists() {
            self.status = "Nothing to copy from that side".into();
            return;
        }
        if overlaps(&src, &dst) {
            self.status = "Not copied: both sides are the same item, or one is inside the other".into();
            return;
        }
        if let Err(err) = crate::backup::before(&dst, self.keep.folders, &self.keep.dir) {
            self.status = format!("Not copied: {err}");
            return;
        }
        match copy_recursive(&src, &dst) {
            Ok(skipped) => {
                self.status = if skipped == 0 {
                    format!("Copied {}", e.name)
                } else {
                    format!("Copied {}; {skipped} link(s) skipped, as links are never followed", e.name)
                };
                self.refresh();
            }
            Err(err) => self.status = format!("Copy failed: {err}"),
        }
    }

    fn delete_entry(&mut self, idx: usize, left: bool) {
        let Some(e) = self.entries.get(idx).cloned() else { return };
        let Some(p) = self.path_of(&e, left) else {
            self.status = "There is no folder on that side".into();
            return;
        };
        if let Err(err) = crate::backup::before(&p, self.keep.folders, &self.keep.dir) {
            self.status = format!("Not deleted: {err}");
            return;
        }
        let res = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
        match res {
            Ok(()) => {
                self.status = format!("Deleted {}", e.name);
                self.refresh();
            }
            Err(err) => self.status = format!("Delete failed: {err}"),
        }
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let c = self.counts();
        let root = |i: usize| self.scanned[i].as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "Not chosen".into());
        let mut rows = vec![
            ("Left folder", root(0)),
            ("Right folder", root(1)),
            ("Files", format!("{} same, {} different", c[0], c[1])),
            ("On one side only", format!("{} left, {} right", c[2], c[3])),
        ];
        if let Some(e) = self.selected.and_then(|i| self.entries.get(i)) {
            rows.push(("Selected", e.rel.clone()));
            for (label, m) in [("Selected, left", e.l), ("Selected, right", e.r)] {
                if let Some(m) = m {
                    let size = if e.is_dir { "Folder".to_string() } else { util::human_size(m.size) };
                    rows.push((label, format!("{size}, {} UTC", util::fmt_time(m.mtime))));
                }
            }
        }
        rows
    }

    pub fn status_line(&self) -> String {
        let c = self.counts();
        let mut s = format!("{} same · {} different · {} left only · {} right only", c[0], c[1], c[2], c[3]);
        if !self.status.is_empty() {
            s.push_str("   ·   ");
            s.push_str(&self.status);
        }
        s
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        self.ask = env.confirm;
        self.keep = env.backups.clone();
        self.poll();
        if self.rx.is_some() {
            ui.ctx().request_repaint();
        }
        let mut refresh = false;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Reload => refresh = true,
                Cmd::Swap => {
                    std::mem::swap(&mut self.left, &mut self.right);
                    refresh = true;
                }
                Cmd::Copy(to_right) => {
                    if let Some(i) = self.selected {
                        self.copy_entry(i, to_right);
                    }
                }
                _ => {}
            }
        }
        Panel::top(ui.scope_id().with("fld_top")).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                chrome::session_buttons(ui, env, actions, chrome::recent_of("folder", &self.left, &self.right, ""));
            });
            ui.columns(2, |cols| {
                for (idx, col) in cols.iter_mut().enumerate() {
                    col.horizontal(|ui| {
                        let w = (ui.available_width() - 80.0).max(60.0);
                        let path = if idx == 1 { &mut self.right } else { &mut self.left };
                        let resp = ui.add(
                            TextEdit::singleline(path)
                                .desired_width(w)
                                .hint_text(if idx == 1 { "Right folder" } else { "Left folder" }),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            refresh = true;
                        }
                        if ui.button("Browse…").clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                *path = p.to_string_lossy().into_owned();
                                refresh = true;
                            }
                        }
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Refresh").on_hover_text("F5").clicked() {
                    refresh = true;
                }
                ui.menu_button("Comparison rules ▾", |ui| {
                    if rules_ui(ui, &mut self.opts) {
                        refresh = true;
                    }
                });
                ui.separator();
                for (f, label) in [
                    (Filter::All, "All"),
                    (Filter::Differences, "Differences"),
                    (Filter::Same, "Same"),
                    (Filter::LeftOnly, "Left only"),
                    (Filter::RightOnly, "Right only"),
                ] {
                    ui.selectable_value(&mut self.filter, f, label);
                }
                ui.separator();
                ui.add(TextEdit::singleline(&mut self.name_filter).desired_width(120.0).hint_text("Filter by name"));
                ui.separator();
                let sel = self.selected;
                let can = sel.is_some();
                if ui.add_enabled(can, egui::Button::new("Copy to right ▶")).clicked() {
                    if let Some(i) = sel {
                        self.copy_entry(i, true);
                    }
                }
                if ui.add_enabled(can, egui::Button::new("◀ Copy to left")).clicked() {
                    if let Some(i) = sel {
                        self.copy_entry(i, false);
                    }
                }
                if ui.add_enabled(can, egui::Button::new("Delete left…")).clicked() {
                    self.pending_delete = sel.map(|i| (i, true));
                }
                if ui.add_enabled(can, egui::Button::new("Delete right…")).clicked() {
                    self.pending_delete = sel.map(|i| (i, false));
                }
                ui.separator();
                if ui.button("Collapse all").clicked() {
                    self.collapsed = self.entries.iter().filter(|e| e.is_dir).map(|e| e.rel.clone()).collect();
                }
                if ui.button("Expand all").clicked() {
                    self.collapsed.clear();
                }
            });
            ui.add_space(2.0);
        });
        if refresh {
            self.refresh();
        }

        egui::CentralPanel::default().show(ui, |ui| {
            let vis = self.visible();
            let font = FontId::proportional(env.font);
            let row_h = (env.font * 1.6).ceil();
            let w = ui.available_width();
            // two mirrored panes (name, size, modified) with the verdict between them
            let center_w = 78.0;
            let pane_w = ((w - center_w) / 2.0).floor();
            let (name_w, size_x, time_x) = (pane_w * 0.50, pane_w * 0.50, pane_w * 0.69);
            let (hrect, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
            for side in 0..2 {
                let x0 = hrect.min.x + side as f32 * (pane_w + center_w);
                for (dx, label) in [(0.0, if side == 0 { "Left" } else { "Right" }), (size_x, "Size"), (time_x, "Modified")] {
                    ui.painter().text(
                        Pos2::new(x0 + dx + 8.0, hrect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(env.font * 0.9),
                        env.pal.muted,
                    );
                }
            }
            ui.separator();
            let mut open_pair: Option<(String, String)> = None;
            let mut toggle: Option<String> = None;
            let mut select: Option<usize> = None;
            let mut ctx_action: Option<(usize, u8)> = None;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_h, vis.len(), |ui, range| {
                for vi in range {
                    let ei = vis[vi];
                    let e = &self.entries[ei];
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());
                    let p = ui.painter();
                    let lrect = Rect::from_min_size(rect.min, Vec2::new(pane_w, row_h));
                    let crect = Rect::from_min_size(Pos2::new(lrect.right(), rect.top()), Vec2::new(center_w, row_h));
                    let rrect = Rect::from_min_size(Pos2::new(crect.right(), rect.top()), Vec2::new(pane_w, row_h));
                    let (band, lbg, rbg) = match e.status {
                        Status::Same => (env.pal.muted, None, None),
                        Status::Different => (env.pal.changed_band, Some(env.pal.changed_bg), Some(env.pal.changed_bg)),
                        Status::LeftOnly => (env.pal.left_band, Some(env.pal.left_only_bg), None),
                        Status::RightOnly => (env.pal.right_band, None, Some(env.pal.right_only_bg)),
                    };
                    let selected = self.selected == Some(ei);
                    for (side, fill, has) in [(lrect, lbg, e.l.is_some()), (rrect, rbg, e.r.is_some())] {
                        if selected {
                            p.rect_filled(side, 0.0, ui.visuals().selection.bg_fill);
                        } else if !has {
                            util::hatch(p, side, env.pal.filler_bg, env.pal.hatch);
                        } else if let Some(c) = fill {
                            p.rect_filled(side, 0.0, c);
                        } else if resp.hovered() {
                            p.rect_filled(side, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
                        }
                    }
                    if e.status != Status::Same {
                        p.rect_filled(crect, 0.0, band.gamma_multiply(if selected { 0.45 } else { 0.22 }));
                        p.rect_filled(Rect::from_min_size(crect.min, Vec2::new(3.0, row_h)), 0.0, band);
                        p.rect_filled(Rect::from_min_size(Pos2::new(crect.right() - 3.0, crect.top()), Vec2::new(3.0, row_h)), 0.0, band);
                    }
                    if selected {
                        let s = egui::Stroke::new(1.5, env.pal.current_outline);
                        p.line_segment([rect.left_top(), rect.right_top()], s);
                        p.line_segment([rect.left_bottom(), rect.right_bottom()], s);
                    }
                    let tc = ui.visuals().text_color();
                    let text_y = rect.center().y;
                    let size_txt = |m: &Option<Meta>| match m {
                        Some(m) if !e.is_dir => util::human_size(m.size),
                        _ => String::new(),
                    };
                    let time_txt = |m: &Option<Meta>| match m {
                        Some(m) => util::fmt_time(m.mtime),
                        None => String::new(),
                    };
                    let sf = FontId::proportional(env.font * 0.92);
                    let indent = e.depth as f32 * 16.0;
                    let arrow = if !e.is_dir { "  " } else if self.collapsed.contains(&e.rel) { "▸ " } else { "▾ " };
                    for (side, meta) in [(0usize, &e.l), (1, &e.r)] {
                        let Some(m) = meta else { continue };
                        let x0 = rect.min.x + side as f32 * (pane_w + center_w);
                        let clip = Rect::from_min_size(Pos2::new(x0, rect.min.y), Vec2::new(name_w, row_h));
                        let label = format!("{arrow}{}{}", e.name, if e.is_dir { "/" } else { "" });
                        p.with_clip_rect(clip).text(Pos2::new(x0 + 8.0 + indent, text_y), Align2::LEFT_CENTER, label, font.clone(), tc);
                        let _ = m;
                    }
                    for (x, txt) in [(0.0, size_txt(&e.l)), (pane_w + center_w, size_txt(&e.r))] {
                        p.text(Pos2::new(rect.min.x + x + size_x + 8.0, text_y), Align2::LEFT_CENTER, txt, sf.clone(), env.pal.muted);
                    }
                    for (x, txt) in [(0.0, time_txt(&e.l)), (pane_w + center_w, time_txt(&e.r))] {
                        p.text(Pos2::new(rect.min.x + x + time_x + 8.0, text_y), Align2::LEFT_CENTER, txt, sf.clone(), env.pal.muted);
                    }
                    let sym = match e.status {
                        Status::Same => "=",
                        Status::Different => match e.left_newer {
                            Some(true) => "◀ newer",
                            Some(false) => "newer ▶",
                            None => "≠",
                        },
                        Status::LeftOnly => "left only",
                        Status::RightOnly => "right only",
                    };
                    p.text(crect.center(), Align2::CENTER_CENTER, sym, FontId::proportional(env.font * 0.82), if e.status == Status::Same { env.pal.muted } else { tc });                    if resp.clicked() {
                        select = Some(ei);
                    }
                    if resp.double_clicked() {
                        if e.is_dir {
                            toggle = Some(e.rel.clone());
                        } else if e.l.is_some() && e.r.is_some() {
                            if let (Some(a), Some(b)) = (self.path_of(e, true), self.path_of(e, false)) {
                                open_pair = Some((a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned()));
                            }
                        }
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Copy to right").clicked() {
                            ctx_action = Some((ei, 0));
                            ui.close();
                        }
                        if ui.button("Copy to left").clicked() {
                            ctx_action = Some((ei, 1));
                            ui.close();
                        }
                        if ui.button("Delete left…").clicked() {
                            ctx_action = Some((ei, 2));
                            ui.close();
                        }
                        if ui.button("Delete right…").clicked() {
                            ctx_action = Some((ei, 3));
                            ui.close();
                        }
                    });
                }
            });
            if let Some(i) = select {
                self.selected = Some(i);
            }
            if let Some(r) = toggle {
                if !self.collapsed.remove(&r) {
                    self.collapsed.insert(r);
                }
            }
            if let Some((l, r)) = open_pair {
                let kind = if util::is_image(&l) {
                    Kind::Image
                } else if util::looks_binary(Path::new(&l)) {
                    Kind::Hex
                } else {
                    Kind::Text
                };
                actions.push(Action::Open(kind, l, r));
            }
            if let Some((i, a)) = ctx_action {
                self.selected = Some(i);
                match a {
                    0 => self.copy_entry(i, true),
                    1 => self.copy_entry(i, false),
                    2 => self.pending_delete = Some((i, true)),
                    _ => self.pending_delete = Some((i, false)),
                }
            }
        });

        if let Some((i, to_right)) = self.pending_copy {
            let name = self.entries.get(i).map(|e| e.name.clone()).unwrap_or_default();
            let (mut go, mut cancel) = (false, ui.input(|i| i.key_pressed(egui::Key::Escape)));
            egui::Window::new("Confirm replace").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ui.ctx(), |ui| {
                ui.label(format!("“{}” is already in the {} folder. Copy over it? Files with the same name are replaced.", name, if to_right { "right" } else { "left" }));
                ui.horizontal(|ui| {
                    go = ui.button("Replace").clicked();
                    cancel |= ui.button("Cancel").clicked();
                });
            });
            if go || cancel {
                self.pending_copy = None;
            }
            if go {
                self.copy_now(i, to_right);
            }
        }

        if let Some((i, left)) = self.pending_delete.filter(|_| !self.ask.delete) {
            self.pending_delete = None;
            self.delete_entry(i, left);
        }
        if let Some((i, left)) = self.pending_delete {
            let name = self.entries.get(i).map(|e| e.name.clone()).unwrap_or_default();
            let mut close = false;
            let mut go = false;
            egui::Window::new("Confirm delete")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ui.ctx(), |ui| {
                    ui.label(format!(
                        "Delete “{}” from the {} folder? {}",
                        name,
                        if left { "left" } else { "right" },
                        if self.keep.folders { "A copy goes to the backup folder first." } else { "This cannot be undone." }
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Delete").clicked() {
                            go = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if go {
                self.delete_entry(i, left);
                self.pending_delete = None;
            } else if close {
                self.pending_delete = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_skips_links_and_counts_them() {
        let dir = std::env::temp_dir().join(format!("diffwright-links-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("a/sub")).unwrap();
        fs::write(dir.join("a/sub/f.txt"), "x").unwrap();
        // a link back up to the parent: a loop if it were followed (Windows needs the right to make links)
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(dir.join("a"), dir.join("a/sub/loop")).is_ok();
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(dir.join("a"), dir.join("a/sub/loop")).is_ok();
        let skipped = copy_recursive(&dir.join("a"), &dir.join("b")).unwrap();
        assert_eq!(skipped, usize::from(linked));
        assert_eq!(fs::read_to_string(dir.join("b/sub/f.txt")).unwrap(), "x");
        assert!(!dir.join("b/sub/loop").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn copying_onto_itself_is_refused() {
        let dir = std::env::temp_dir().join(format!("diffwright-overlap-{}", std::process::id()));
        fs::create_dir_all(dir.join("a")).unwrap();
        assert!(overlaps(&dir.join("a"), &dir.join("a")));
        assert!(overlaps(&dir.join("a"), &dir.join("a").join("new")));
        assert!(!overlaps(&dir.join("a"), &dir.join("b")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn timestamp_rules() {
        let o = FolderOpts::default();
        assert!(time_equal(2, &o));
        assert!(!time_equal(3, &o));
        assert!(!time_equal(3600, &o));
        assert!(time_equal(3600, &FolderOpts { ignore_dst: true, ..o }));
        assert!(time_equal(5 * 3600 + 1, &FolderOpts { ignore_tz: true, ..o }));
        assert!(!time_equal(5 * 3600 + 600, &FolderOpts { ignore_tz: true, ..o }));
        assert!(time_equal(30000, &FolderOpts { tolerance_secs: MAX_TOLERANCE_SECS, ..o }));
    }

    #[test]
    fn scans_names_sizes_and_contents() {
        let dir = std::env::temp_dir().join(format!("diffwright-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, text) in [("l/sub/deep/a.txt", "one"), ("r/sub/deep/a.txt", "two"), ("l/sub/Same.txt", "same"), ("r/sub/same.txt", "same"), ("l/calm/b.txt", "b"), ("r/calm/b.txt", "b"), ("l/x.cs", "1"), ("r/x.vb", "1"), ("l/only.txt", "o")] {
            fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
            fs::write(dir.join(path), text).unwrap();
        }
        let o = FolderOpts { contents: true, align_ext: true, ..Default::default() };
        let out = scan_all(Some(dir.join("l")), Some(dir.join("r")), &o);
        let got: Vec<(&str, Status)> = out.iter().map(|e| (e.rel.as_str(), e.status)).collect();
        use Status::{Different, LeftOnly, Same};
        assert_eq!(got, [("calm", Same), ("calm/b.txt", Same), ("sub", Different), ("sub/deep", Different), ("sub/deep/a.txt", Different), ("sub/Same.txt", Same), ("only.txt", LeftOnly), ("x.cs", Same)]);
        let same = out.iter().find(|e| e.rel == "sub/Same.txt").unwrap();
        assert_eq!((same.l.unwrap().size, same.r.unwrap().size), (4, 4));
        assert!(same.l.unwrap().mtime.is_some());
        fs::remove_dir_all(dir).unwrap();
    }
}
