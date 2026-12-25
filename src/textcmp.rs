//! Side-by-side text comparison with in-line highlights, hunk copying and editing.

mod caret;
mod history;
mod incremental;

use caret::{Caret, Pos as TextPos};
use crate::chrome;
use history::{History, Snapshot};
use crate::diff::{self, DiffOptions, Row, RowKind};
use crate::textedit::modified_at;
use crate::syntax::{self, Lang};
use crate::util;
use crate::{Action, Cmd, Env, Info};
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Panel, Pos2, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Vec2, RichText, text::LayoutJob,
};
use std::ops::Range;



#[derive(Clone, Copy)]
enum RowAct {
    CopyAcross,
    InsertBelow,
    Delete,
}

pub struct TextTab {
    pub left_path: String,
    pub right_path: String,
    pub left: String,
    pub right: String,
    pub opts: DiffOptions,
    pub patience: bool,
    ll: Vec<String>,
    rl: Vec<String>,
    rows: Vec<Row>,
    hunks: Vec<Range<usize>>,
    cur: usize,
    max_chars: usize,
    pub diffs_only: bool,
    /// Show only the lines that match.
    same_only: bool,
    /// The line picked by a click, shown in full under the panes.
    sel_row: usize,
    /// The date, size, encoding and line ends under each path.
    /// Modified date of each loaded file.
    when: [String; 2],
    eol: [&'static str; 2],
    lang: [Lang; 2],
    tab: [usize; 2],
    pub syntax_on: bool,
    /// First visible row and how many rows fit, as last drawn, for the overview map.
    vp: (usize, usize),
    pub show_ws: bool,
    /// For each side and line: does it start inside a block comment?
    block: [Vec<bool>; 2],
    undo: History,
    redo: History,
    /// The typing cursor, once the text has been clicked.
    caret: Option<Caret>,
    /// Side and line being typed on, so that a run of typing is one step to undo.
    typing: Option<(bool, usize)>,
    /// Bring the cursor into view when next drawn, and give the text the keyboard.
    follow: bool,
    grab_keys: bool,
    /// A drag over the text is selecting.
    selecting: bool,
    /// Which row and side a right-click menu is about.
    ctx_target: std::cell::Cell<(usize, bool)>,
    load_secs: f32,
    /// Find bar: text, case, and every line (row, on the right side) that holds a match.
    find_open: bool,
    find_text: String,
    find_case: bool,
    find_matches: Vec<(usize, bool)>,
    find_cur: usize,
    find_dirty: bool,
    find_focus: bool,
    /// Go to line bar.
    goto_open: bool,
    goto_text: String,
    goto_right: bool,
    goto_focus: bool,    /// Lines of context kept around each difference in "Diffs only" view.
    pub context_lines: usize,
    pub edit_mode: bool,
    pub left_dirty: bool,
    pub right_dirty: bool,
    status: String,
    scroll_to: Option<usize>,
    /// The files that were actually loaded: saving writes to these, not to a half-typed path.
    files: [String; 2],
    bom: [bool; 2],
    lossy: [bool; 2],
    keep: crate::settings::Backups,
    /// When each file was last read or written, to notice another program changing it.
    stamp: [Option<std::time::SystemTime>; 2],
    overwrite_armed: [bool; 2],
    /// The path given for this side does not exist: it shows as empty and cannot be edited.
    missing: [bool; 2],
    /// Auto-indent inserted lines; say how many lines a filtered view hides.
    pub auto_indent: bool,
    pub filtered_counts: bool,
    /// A reload was asked for once while there are unsaved changes.
    reload_armed: bool,
    pending: Vec<Cmd>,
    /// How far both panes are scrolled to the right, in points.
    hscroll: f32,
}

impl TextTab {
    pub fn new(left_path: &str, right_path: &str, opts: DiffOptions, patience: bool) -> Self {
        let mut t = Self {
            left_path: left_path.to_string(),
            right_path: right_path.to_string(),
            left: String::new(),
            right: String::new(),
            opts,
            patience,
            ll: vec![],
            rl: vec![],
            rows: vec![],
            hunks: vec![],
            cur: 0,
            max_chars: 0,
            diffs_only: false,
            same_only: false,
            sel_row: 0,
            when: Default::default(),
            eol: [""; 2],
            lang: [Lang::Plain; 2],
            tab: [crate::formats::DEFAULT_TAB; 2],
            syntax_on: true,
            vp: (0, 0),
            show_ws: false,
            block: Default::default(),
            undo: Default::default(),
            redo: Default::default(),
            caret: None,
            typing: None,
            follow: false,
            grab_keys: false,
            selecting: false,
            ctx_target: std::cell::Cell::new((0, false)),
            load_secs: 0.0,
            find_open: false,
            find_text: String::new(),
            find_case: false,
            find_matches: Vec::new(),
            find_cur: 0,
            find_dirty: false,
            find_focus: false,
            goto_open: false,
            goto_text: String::new(),
            goto_right: false,
            goto_focus: false,            context_lines: 2,
            edit_mode: false,
            left_dirty: false,
            right_dirty: false,
            status: String::new(),
            scroll_to: None,
            files: Default::default(),
            bom: [false; 2],
            lossy: [false; 2],
            keep: Default::default(),
            stamp: [None; 2],
            overwrite_armed: [false; 2],
            missing: [false; 2],
            auto_indent: true,
            filtered_counts: true,
            reload_armed: false,
            pending: Vec::new(),
            hscroll: 0.0,
        };
        t.reload_both();
        t
    }

    pub fn from_text(left: &str, right: &str, opts: DiffOptions) -> Self {
        let mut t = Self::new("", "", opts, false);
        t.left = left.to_string();
        t.right = right.to_string();
        t.lang = [Lang::Rust; 2];
        t.recompute();
        t
    }

    pub fn title(&self) -> String {
        let l = if self.left_path.is_empty() { "Left".into() } else { util::file_name(&self.left_path) };
        let r = if self.right_path.is_empty() { "Right".into() } else { util::file_name(&self.right_path) };
        format!("{l} ↔ {r}")
    }

    fn reload_both(&mut self) {
        let started = std::time::Instant::now();
        self.status.clear();
        for side in 0..2 {
            let path = if side == 0 { self.left_path.clone() } else { self.right_path.clone() };
            self.missing[side] = false;
            if path.is_empty() {
                continue;
            }
            // nothing loaded on this side yet and no such file: compare the other side against nothing
            if self.files[side].is_empty() && !std::path::Path::new(&path).exists() {
                self.missing[side] = true;
                continue;
            }
            match util::read_text_file(&path) {
                Ok(f) => {
                    self.files[side] = path.clone();
                    self.bom[side] = f.bom;
                    self.lossy[side] = f.lossy;
                    self.when[side] = file_when(&path);
                    self.stamp[side] = modified_at(&path);
                    self.overwrite_armed[side] = false;
                    self.lang[side] = Lang::for_path(&path);
                    self.tab[side] = crate::formats::tab_width(&path);
                    if f.lossy {
                        self.status = format!("{} is not UTF-8 text: it can be viewed but not saved", util::file_name(&self.files[side]));
                    }
                    if side == 0 {
                        self.left = f.text;
                        self.left_dirty = false;
                    } else {
                        self.right = f.text;
                        self.right_dirty = false;
                    }
                }
                Err(e) => self.status = e,
            }
        }
        self.undo.clear();
        self.redo.clear();
        self.caret = None;
        self.typing = None;
        self.recompute();
        self.load_secs = started.elapsed().as_secs_f32();
        if !self.hunks.is_empty() {
            self.cur = 0;
            self.scroll_to = Some(self.hunks[0].start);
        }
    }

    /// Reloading throws away unsaved changes, so the first request only warns.
    fn request_reload(&mut self) {
        if (self.left_dirty || self.right_dirty) && !self.reload_armed {
            self.reload_armed = true;
            self.status = "Unsaved changes: reload again to discard them".into();
            return;
        }
        self.reload_armed = false;
        self.reload_both();
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let st = diff::stats(&self.rows);
        let name = |side: usize| match &self.files[side] {
            p if !p.is_empty() => p.clone(),
            _ if self.missing[side] => "File not found".to_string(),
            _ => "Not from a file".to_string(),
        };
        vec![
            ("Left file", name(0)),
            ("Right file", name(1)),
            ("Differences", self.hunks.len().to_string()),
            ("Lines", format!("{} left, {} right", self.ll.len(), self.rl.len())),
            ("Matching", format!("{} same, {} minor", st.same, st.unimportant)),
            ("Differing", format!("{} changed, {} left only, {} right only", st.changed, st.left_only, st.right_only)),
        ]
    }

    /// What to say when there is no difference to show: whether the two are wholly the same.
    fn no_difference(&self) -> Option<&'static str> {
        // a named file has to have been read; two that both failed to load are not "identical"
        let there = |path: &str, read: &str, text: &str| if path.is_empty() { !text.is_empty() } else { path == read };
        let loaded = there(&self.left_path, &self.files[0], &self.left) && there(&self.right_path, &self.files[1], &self.right);
        if !loaded || !self.hunks.is_empty() || self.missing != [false; 2] {
            return None;
        }
        // text that was not UTF-8 may hide a difference in what is shown
        Some(if self.lossy != [false; 2] {
            "No differences in the text shown; a side is not UTF-8, so compare as Hex to be sure"
        } else if self.left != self.right {
            "No differences under the current rules, but the two are not exactly the same"
        } else if self.bom[0] != self.bom[1] {
            "The text is the same; only one side starts with a byte order mark"
        } else {
            "The two sides are identical"
        })
    }

    /// The cells along the bottom of the window: how many differences, the state of the line, edit mode, load time.
    pub fn status_cells(&self) -> Vec<String> {
        let n = self.hunks.len();
        let mut cells = vec![if n == 0 { "No differences".to_string() } else { format!("{n} difference section(s)") }];
        if n > 0 {
            cells.push(format!("Section {} of {n}", self.cur + 1));
        }
        if let Some(row) = self.rows.get(self.sel_row) {
            cells.push(row_state(row.kind).to_string());
        }
        if let Some(c) = self.caret {
            cells.push(format!("{}: {}", c.at.line + 1, c.at.col + 1));
        }
        cells.push(if self.caret.is_some() { "Insert" } else { "Browse" }.to_string());
        let hidden = self.rows.len() - self.view_indices().len();
        if self.filtered_counts && hidden > 0 {
            cells.push(format!("{hidden} lines hidden"));
        }
        if self.files.iter().any(|f| !f.is_empty()) {
            cells.push(format!("Load time: {:.2} seconds", self.load_secs));
        }
        if !self.status.is_empty() {
            cells.push(self.status.clone());
        }
        cells
    }

    pub fn status_line(&self) -> String {
        let mut s = match self.hunks.len() {
            0 => "No differences with the current rules".to_string(),
            n => format!("{n} difference section(s)   ·   Difference {} of {n}", self.cur + 1),
        };
        if let Some(row) = self.rows.get(self.sel_row) {
            s.push_str(&format!("   ·   {}", row_state(row.kind)));
        }
        if self.files.iter().any(|f| !f.is_empty()) {
            s.push_str(&format!("   ·   Load time: {:.2} seconds", self.load_secs));
        }
        if !self.status.is_empty() {
            s.push_str("   ·   ");
            s.push_str(&self.status);
        }
        s
    }
    pub fn recompute(&mut self) {
        let l: Vec<&str> = diff::split_lines(&self.left);
        let r: Vec<&str> = diff::split_lines(&self.right);
        self.rows = diff::align_lines(&l, &r, &self.opts, self.patience);
        self.max_chars = l
            .iter()
            .chain(r.iter())
            .map(|s| s.chars().count() + s.matches('\t').count() * (self.tab[0].max(self.tab[1]) - 1))
            .max()
            .unwrap_or(0);
        self.ll = l.iter().map(|s| s.to_string()).collect();
        self.rl = r.iter().map(|s| s.to_string()).collect();
        self.block = [syntax::block_states(self.lang[0], &self.ll), syntax::block_states(self.lang[1], &self.rl)];
        self.finish_compare();
    }

    /// What follows from the rows, however they were worked out.
    fn finish_compare(&mut self) {
        self.hunks = diff::hunks(&self.rows);
        self.eol = [eol_name(&self.left), eol_name(&self.right)];
        if self.cur >= self.hunks.len() {
            self.cur = self.hunks.len().saturating_sub(1);
        }
        self.find_dirty = true;
        self.fix_caret();
    }

    /// Makes sure the row can be seen, whatever view is on, then scrolls to it and selects it.
    fn reveal(&mut self, row: usize) {
        if !self.view_indices().contains(&row) {
            self.diffs_only = false;
            self.same_only = false;
        }
        self.sel_row = row;
        self.scroll_to = Some(row);
    }

    fn refresh_find(&mut self) {
        self.find_dirty = false;
        self.find_matches.clear();
        if self.find_text.is_empty() {
            return;
        }
        for (ri, row) in self.rows.iter().enumerate() {
            if row.left.is_some_and(|l| !find_ranges(&self.ll[l], &self.find_text, self.find_case).is_empty()) {
                self.find_matches.push((ri, false));
            }
            if row.right.is_some_and(|r| !find_ranges(&self.rl[r], &self.find_text, self.find_case).is_empty()) {
                self.find_matches.push((ri, true));
            }
        }
        self.find_cur = self.find_cur.min(self.find_matches.len().saturating_sub(1));
    }

    /// Jumps to the next (1) or previous (-1) match, wrapping round at the ends.
    fn find_step(&mut self, dir: isize) {
        if self.find_dirty {
            self.refresh_find();
        }
        let n = self.find_matches.len();
        if n == 0 {
            self.status = if self.find_text.is_empty() { "Type something to find".into() } else { format!("\"{}\" was not found", self.find_text) };
            return;
        }
        self.find_cur = (self.find_cur as isize + dir).rem_euclid(n as isize) as usize;
        self.reveal(self.find_matches[self.find_cur].0);
    }

    /// After the text changes: the first match at or after the selected line.
    fn find_from_selection(&mut self) {
        self.refresh_find();
        if self.find_matches.is_empty() {
            return;
        }
        self.find_cur = self.find_matches.iter().position(|m| m.0 >= self.sel_row).unwrap_or(0);
        self.reveal(self.find_matches[self.find_cur].0);
    }

    fn go_to_line(&mut self) {
        let Ok(n) = self.goto_text.trim().parse::<usize>() else {
            self.status = "Type a line number".into();
            return;
        };
        let found = self.rows.iter().position(|r| if self.goto_right { r.right } else { r.left } == n.checked_sub(1));
        match found {
            Some(row) => {
                self.reveal(row);
                self.goto_open = false;
                self.status.clear();
            }
            None => {
                let len = if self.goto_right { self.rl.len() } else { self.ll.len() };
                self.status = format!("There is no line {n}: the {} side has {len} lines", if self.goto_right { "right" } else { "left" });
            }
        }
    }
    fn goto_hunk(&mut self, i: usize) {
        if self.hunks.is_empty() {
            return;
        }
        self.cur = i.min(self.hunks.len() - 1);
        let start = self.hunks[self.cur].start;
        self.scroll_to = Some(start);
        // the line in use, and the cursor if there is one, go with it
        self.sel_row = start;
        let row = self.rows[start];
        if let Some(c) = &mut self.caret {
            if let Some(line) = if c.right { row.right } else { row.left } {
                c.move_to(TextPos { line, col: 0 }, false);
            }
        }
    }

    /// Copy the current difference from one side to the other.
    fn copy_hunk(&mut self, to_right: bool) {
        let Some(h) = self.hunks.get(self.cur).cloned() else { return };
        if self.lossy[if to_right { 0 } else { 1 }] {
            self.status = "That side is not UTF-8 text, so copying from it would damage characters".into();
            return;
        }
        if !self.writable(to_right) {
            return;
        }
        self.snapshot();
        let (src_lines, dst_lines): (&Vec<String>, &Vec<String>) =
            if to_right { (&self.ll, &self.rl) } else { (&self.rl, &self.ll) };
        let pick = |r: &Row, src: bool| if to_right == src { r.left } else { r.right };
        let src_idx: Vec<usize> = self.rows[h.clone()].iter().filter_map(|r| pick(r, true)).collect();
        let dst_idx: Vec<usize> = self.rows[h.clone()].iter().filter_map(|r| pick(r, false)).collect();
        let (start, end) = match (dst_idx.first(), dst_idx.last()) {
            (Some(&a), Some(&b)) => (a, b + 1),
            _ => {
                let next = self.rows[h.end..].iter().find_map(|r| pick(r, false)).unwrap_or(dst_lines.len());
                (next, next)
            }
        };
        let mut out: Vec<String> = dst_lines.clone();
        let repl: Vec<String> = src_idx.iter().map(|&i| src_lines[i].clone()).collect();
        out.splice(start..end, repl);
        let dst_text = if to_right { &self.right } else { &self.left };
        let eol = if dst_text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut joined = out.join(eol);
        if !out.is_empty() && (dst_text.ends_with('\n') || dst_text.is_empty()) {
            joined.push_str(eol);
        }
        if to_right {
            self.right = joined;
            self.right_dirty = true;
        } else {
            self.left = joined;
            self.left_dirty = true;
        }
        self.recompute();
        if self.cur < self.hunks.len() {
            self.scroll_to = Some(self.hunks[self.cur].start);
        }
    }

    fn as_it_is(&self) -> Snapshot {
        Snapshot { left: self.left.clone(), right: self.right.clone(), left_dirty: self.left_dirty, right_dirty: self.right_dirty }
    }

    fn snapshot(&mut self) {
        self.undo.push(self.as_it_is());
        self.redo.clear();
    }

    fn undo_step(&mut self, redo: bool) {
        let stack = if redo { &mut self.redo } else { &mut self.undo };
        let Some(s) = stack.pop() else {
            self.status = format!("Nothing to {}", if redo { "redo" } else { "undo" });
            return;
        };
        let now = self.as_it_is();
        if redo {
            self.undo.push(now);
        } else {
            self.redo.push(now);
        }
        Snapshot { left: self.left, right: self.right, left_dirty: self.left_dirty, right_dirty: self.right_dirty } = s;
        self.typing = None;
        self.recompute_edit();
        self.status = if redo { "Redone" } else { "Undone" }.into();
    }

    /// False, with a message, when the side was not valid UTF-8 and so must not be changed.
    fn writable(&mut self, right: bool) -> bool {
        if self.missing[right as usize] {
            self.status = "That file was not found, so there is nothing to change on that side".into();
            return false;
        }
        if self.lossy[right as usize] {
            self.status = "That side is not UTF-8 text, so it cannot be changed here".into();
            return false;
        }
        true
    }

    fn side_lines(&self, right: bool) -> Vec<String> {
        if right { self.rl.clone() } else { self.ll.clone() }
    }

    fn set_lines(&mut self, right: bool, lines: Vec<String>) {
        let joined = join_for(if right { &self.right } else { &self.left }, &lines);
        if right {
            self.right = joined;
            self.right_dirty = true;
        } else {
            self.left = joined;
            self.left_dirty = true;
        }
        self.recompute_edit();
    }

    /// Where a line goes when this row has none on the side: before the next line that does have one.
    fn insert_pos(&self, row: usize, right: bool) -> usize {
        let pick = |r: &Row| if right { r.right } else { r.left };
        self.rows[row + 1..].iter().find_map(pick).unwrap_or(if right { self.rl.len() } else { self.ll.len() })
    }

    fn row_action(&mut self, act: RowAct, row: usize, right: bool) {
        let Some(r) = self.rows.get(row).copied() else { return };
        let mine = if right { r.right } else { r.left };
        let theirs = if right { r.left } else { r.right };
        match act {
            RowAct::CopyAcross => {
                let Some(src) = mine else { return };
                if self.lossy[right as usize] {
                    self.status = "That side is not UTF-8 text, so copying from it would damage characters".into();
                    return;
                }
                let text = if right { self.rl[src].clone() } else { self.ll[src].clone() };
                let dst_right = !right;
                if !self.writable(dst_right) {
                    return;
                }
                let mut lines = self.side_lines(dst_right);
                match theirs {
                    Some(d) => lines[d] = text,
                    None => lines.insert(self.insert_pos(row, dst_right), text),
                }
                self.snapshot();
                self.set_lines(dst_right, lines);
            }
            RowAct::InsertBelow => {
                if !self.writable(right) {
                    return;
                }
                let pos = match mine {
                    Some(i) => i + 1,
                    None => self.insert_pos(row, right),
                };
                let mut lines = self.side_lines(right);
                self.typing = None;
                let indent: String = match pos.checked_sub(1).and_then(|i| lines.get(i)) {
                    Some(above) if self.auto_indent => above.chars().take_while(|c| *c == ' ' || *c == '\t').collect(),
                    _ => String::new(),
                };
                lines.insert(pos, indent.clone());
                self.snapshot();
                self.set_lines(right, lines);
                self.caret = Some(Caret::new(right, TextPos { line: pos, col: indent.chars().count() }));
                self.grab_keys = true;
            }
            RowAct::Delete => {
                let Some(i) = mine else { return };
                if !self.writable(right) {
                    return;
                }
                let mut lines = self.side_lines(right);
                lines.remove(i);
                self.snapshot();
                self.set_lines(right, lines);
            }
        }
    }

    fn set_eol(&mut self, right: bool, crlf: bool) {
        if !self.writable(right) {
            return;
        }
        self.snapshot();
        let t = if right { &mut self.right } else { &mut self.left };
        let unix = t.replace("\r\n", "\n");
        *t = if crlf { unix.replace('\n', "\r\n") } else { unix };
        if right {
            self.right_dirty = true;
        } else {
            self.left_dirty = true;
        }
        self.recompute();
    }

    fn set_bom(&mut self, right: bool, bom: bool) {
        if self.lossy[right as usize] || self.bom[right as usize] == bom {
            return;
        }
        self.bom[right as usize] = bom;
        if right {
            self.right_dirty = true;
        } else {
            self.left_dirty = true;
        }
    }

    fn save(&mut self, right: bool) {
        let side = right as usize;
        let (dirty, text) = if right { (self.right_dirty, &self.right) } else { (self.left_dirty, &self.left) };
        let path = &self.files[side];
        if !dirty {
            return;
        }
        if path.is_empty() {
            self.status = "This side was not loaded from a file".into();
            return;
        }
        if self.lossy[side] {
            self.status = "Not saved: the file is not UTF-8 text".into();
            return;
        }
        if modified_at(path) != self.stamp[side] && !self.overwrite_armed[side] {
            self.overwrite_armed[side] = true;
            self.status = format!("{} changed on disk since it was opened: save again to overwrite it", util::file_name(path));
            return;
        }
        if let Err(e) = crate::backup::before(std::path::Path::new(path), self.keep.saves, &self.keep.dir) {
            self.status = format!("Not saved: {e}");
            return;
        }
        match util::write_text_file(path, text, self.bom[side]) {
            Ok(()) => {
                self.status = format!("Saved {}", util::file_name(path));
                self.stamp[side] = modified_at(path);
                self.overwrite_armed[side] = false;
                if right {
                    self.right_dirty = false;
                } else {
                    self.left_dirty = false;
                }
            }
            Err(e) => self.status = format!("Could not save: {e}"),
        }
    }
    fn view_indices(&self) -> Vec<usize> {
        if self.same_only {
            return (0..self.rows.len()).filter(|&i| self.rows[i].kind == RowKind::Same).collect();
        }
        if !self.diffs_only {
            return (0..self.rows.len()).collect();
        }
        let ctx = self.context_lines;
        let mut keep = vec![false; self.rows.len()];
        for h in &self.hunks {
            let a = h.start.saturating_sub(ctx);
            let b = (h.end + ctx).min(self.rows.len());
            for k in keep.iter_mut().take(b).skip(a) {
                *k = true;
            }
        }
        keep.iter().enumerate().filter(|(_, k)| **k).map(|(i, _)| i).collect()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        self.keep = env.backups.clone();
        let mut changed_opts = false;
        let mut reload = false;
        let mut copy: Option<bool> = None;
        let mut save: Option<bool> = None;
        let mut go: Option<isize> = None;
        let mut swap = false;
        let mut find_req: Option<isize> = None;
        let mut find_edited = false;
        let mut goto_req = false;
        let mut lang_changed = false;
        let mut eol_req: Option<(bool, bool)> = None;
        let mut bom_req: Option<(bool, bool)> = None;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Next => go = Some(1),
                Cmd::Prev => go = Some(-1),
                Cmd::Copy(to_right) => copy = Some(to_right),
                Cmd::Swap => swap = true,
                Cmd::Reload => reload = true,
                Cmd::Save(right) => save = Some(right),
                Cmd::DiffsOnly => {
                    self.diffs_only = !self.diffs_only;
                    self.same_only = false;
                }
                Cmd::EditMode => self.edit_mode = !self.edit_mode,
                Cmd::Undo => self.undo_step(false),
                Cmd::Redo => self.undo_step(true),
                Cmd::Find => {
                    self.find_open = true;
                    self.find_focus = true;
                    self.goto_open = false;
                }
                Cmd::FindNext | Cmd::FindPrev => {
                    if self.find_text.is_empty() {
                        self.find_open = true;
                        self.find_focus = true;
                    } else {
                        find_req = Some(if matches!(cmd, Cmd::FindNext) { 1 } else { -1 });
                    }
                }
                Cmd::GoToLine => {
                    self.goto_open = true;
                    self.goto_focus = true;
                    self.find_open = false;
                }
            }
        }
        Panel::top(ui.scope_id().with("txt_top")).show(ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                chrome::session_buttons(ui, env, actions, chrome::recent_of("text", &self.left_path, &self.right_path, ""));
                ui.separator();
                let all = !self.diffs_only && !self.same_only;
                if chrome::tool_button(ui, "≡", "All", all, true).on_hover_text("Show every line").clicked() {
                    self.diffs_only = false;
                    self.same_only = false;
                }
                if chrome::tool_button(ui, "≠", "Diffs", self.diffs_only && !self.same_only, true).on_hover_text("Show only the differences, with a little context").clicked() {
                    self.diffs_only = true;
                    self.same_only = false;
                }
                if chrome::tool_button(ui, "=", "Same", self.same_only, true).on_hover_text("Show only the lines that match").clicked() {
                    self.same_only = true;
                    self.diffs_only = false;
                }
                ui.separator();
                let ctx_icon = self.context_lines.to_string();
                if chrome::tool_button(ui, &ctx_icon, "Context", false, true)
                    .on_hover_text("Lines of context kept around each difference in the Diffs view: click to change (0, 2, 5, 10)")
                    .clicked()
                {
                    self.context_lines = match self.context_lines { 0 => 2, 1..=2 => 5, 3..=5 => 10, _ => 0 };
                }
                if chrome::tool_button(ui, "~", "Minor", self.opts.ignore_unimportant, true)
                    .on_hover_text("Ignore minor differences: on, they count as the same; off, they show in blue")
                    .clicked()
                {
                    self.opts.ignore_unimportant = !self.opts.ignore_unimportant;
                    changed_opts = true;
                }
                ui.menu_button("Rules ▾", |ui| {
                    changed_opts |= ui
                        .checkbox(&mut self.opts.ignore_unimportant, "Ignore minor differences")
                        .on_hover_text("Counts minor differences as the same")
                        .changed();
                    ui.separator();
                    ui.label("Minor, shown in blue:");
                    changed_opts |= ui.checkbox(&mut self.opts.ignore_edge_ws, "Spaces at line edges").changed();
                    changed_opts |= ui.checkbox(&mut self.opts.ignore_blank_lines, "Blank lines").changed();
                    changed_opts |= ui.checkbox(&mut self.opts.ignore_all_ws, "All spaces").changed();
                    changed_opts |= ui.checkbox(&mut self.opts.ignore_case, "Case").changed();
                    ui.separator();
                    changed_opts |= ui.checkbox(&mut self.patience, "Patience algorithm").on_hover_text("Often reads better for code").changed();
                });
                ui.menu_button("Format ▾", |ui| {
                    ui.checkbox(&mut self.syntax_on, "Syntax colours");
                    ui.checkbox(&mut self.show_ws, "Show spaces and tabs");
                });
                ui.separator();
                if chrome::tool_button(ui, "▶", "To right", false, true).on_hover_text("Make the right side match the left for this difference").clicked() {
                    copy = Some(true);
                }
                if chrome::tool_button(ui, "◀", "To left", false, true).on_hover_text("Make the left side match the right for this difference").clicked() {
                    copy = Some(false);
                }
                ui.separator();
                if chrome::tool_button(ui, "▼", "Next Section", false, true).on_hover_text(crate::keys::tip("Next difference", "next", &env.keys)).clicked() {
                    go = Some(1);
                }
                if chrome::tool_button(ui, "▲", "Prev Section", false, true).on_hover_text(crate::keys::tip("Previous difference", "prev", &env.keys)).clicked() {
                    go = Some(-1);
                }
                ui.separator();
                if chrome::tool_button(ui, "⇄", "Swap", false, true).on_hover_text("Swap the two sides").clicked() {
                    swap = true;
                }
                if chrome::tool_button(ui, "↻", "Reload", false, true).on_hover_text(crate::keys::tip("Reload both files from disk", "reload", &env.keys)).clicked() {
                    reload = true;
                }
                if chrome::tool_button(ui, "✎", "Edit", self.edit_mode, true).on_hover_text("Edit both sides as plain text").clicked() {
                    self.edit_mode = !self.edit_mode;
                }
            });
            ui.add_space(2.0);
            ui.columns(2, |cols| {
                for (idx, col) in cols.iter_mut().enumerate() {
                    let right = idx == 1;
                    col.horizontal(|ui| {
                        let w = (ui.available_width() - 180.0).max(60.0);
                        let (path, dirty) = if right {
                            (&mut self.right_path, self.right_dirty)
                        } else {
                            (&mut self.left_path, self.left_dirty)
                        };
                        let resp = ui.add(
                            TextEdit::singleline(path)
                                .desired_width(w)
                                .hint_text(if right { "Right file path" } else { "Left file path" }),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            reload = true;
                        }
                        ui.menu_button("▾", |ui| {
                            if env.recent.is_empty() {
                                ui.label("No recent files yet");
                            }
                            for p in &env.recent {
                                if ui.button(util::file_name(p)).on_hover_text(p).clicked() {
                                    *path = p.clone();
                                    reload = true;
                                    ui.close();
                                }
                            }
                        });
                        if ui.button("Browse…").clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_file() {
                                *path = p.to_string_lossy().into_owned();
                                reload = true;
                            }
                        }
                        if ui.add_enabled(dirty, egui::Button::new("Save")).clicked() {
                            save = Some(right);
                        }
                    });
                    col.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let m = |s: String| RichText::new(s).size(12.0).color(env.pal.muted);
                        let bytes = (if idx == 1 { self.right.len() } else { self.left.len() }) + if self.bom[idx] { 3 } else { 0 };
                        let has_text = bytes > 0 || !self.files[idx].is_empty();
                        if !self.when[idx].is_empty() {
                            ui.label(m(self.when[idx].clone()));
                        }
                        if self.missing[idx] {
                            ui.label(RichText::new("File not found").size(12.0).color(env.pal.changed_band));
                        } else {
                            ui.label(m(if has_text { format!("{} bytes", thousands(bytes as u64)) } else { "Not from a file".into() }));
                        }
                        ui.menu_button(m(self.lang[idx].name().to_string()), |ui| {
                            for l in Lang::ALL {
                                if ui.selectable_label(self.lang[idx] == l, l.name()).clicked() {
                                    self.lang[idx] = l;
                                    lang_changed = true;
                                    ui.close();
                                }
                            }
                        });
                        let enc = if self.lossy[idx] { "Not UTF-8" } else if self.bom[idx] { "UTF-8 BOM" } else { "UTF-8" };
                        ui.add_enabled_ui(!self.lossy[idx], |ui| {
                            ui.menu_button(m(enc.to_string()), |ui| {
                                if ui.selectable_label(!self.bom[idx], "UTF-8").clicked() {
                                    bom_req = Some((right, false));
                                    ui.close();
                                }
                                if ui.selectable_label(self.bom[idx], "UTF-8 with BOM").clicked() {
                                    bom_req = Some((right, true));
                                    ui.close();
                                }
                            });
                        });
                        if !self.eol[idx].is_empty() {
                            ui.menu_button(m(self.eol[idx].to_string()), |ui| {
                                if ui.button("PC (CRLF): convert").clicked() {
                                    eol_req = Some((right, true));
                                    ui.close();
                                }
                                if ui.button("Unix (LF): convert").clicked() {
                                    eol_req = Some((right, false));
                                    ui.close();
                                }
                            });
                        }
                    });
                }
            });
            if self.find_open {
                ui.horizontal(|ui| {
                    ui.label("Find:");
                    let r = ui.add(TextEdit::singleline(&mut self.find_text).id(ui.scope_id().with("find_box")).desired_width(240.0).hint_text("text to find in either file"));
                    if self.find_focus {
                        r.request_focus();
                        self.find_focus = false;
                    }
                    if r.changed() {
                        find_edited = true;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        find_req = Some(if ui.input(|i| i.modifiers.shift) { -1 } else { 1 });
                        r.request_focus();
                    }
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.find_open = false;
                    }
                    if ui.checkbox(&mut self.find_case, "Match case").changed() {
                        self.find_dirty = true;
                        find_edited = true;
                    }
                    if ui.button("▼ Next").on_hover_text("F3").clicked() {
                        find_req = Some(1);
                    }
                    if ui.button("▲ Previous").on_hover_text("Shift+F3").clicked() {
                        find_req = Some(-1);
                    }
                    let count = if self.find_text.is_empty() {
                        String::new()
                    } else if self.find_matches.is_empty() {
                        "No matches".to_string()
                    } else {
                        format!("{} of {}", self.find_cur + 1, self.find_matches.len())
                    };
                    ui.label(RichText::new(count).color(env.pal.muted));
                    if ui.button("✕").on_hover_text("Close (Esc)").clicked() {
                        self.find_open = false;
                    }
                });
            }
            if self.goto_open {
                ui.horizontal(|ui| {
                    ui.label("Go to line:");
                    let r = ui.add(TextEdit::singleline(&mut self.goto_text).id(ui.scope_id().with("goto_box")).desired_width(90.0).hint_text("number"));
                    if self.goto_focus {
                        r.request_focus();
                        self.goto_focus = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        goto_req = true;
                    }
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.goto_open = false;
                    }
                    ui.selectable_value(&mut self.goto_right, false, "Left file");
                    ui.selectable_value(&mut self.goto_right, true, "Right file");
                    if ui.button("Go").clicked() {
                        goto_req = true;
                    }
                    if ui.button("✕").on_hover_text("Close (Esc)").clicked() {
                        self.goto_open = false;
                    }
                });
            }
            ui.add_space(2.0);
        });        if self.edit_mode {
            let mut edited = false;
            egui::CentralPanel::default().show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.columns(2, |cols| {
                        let l = cols[0].add_enabled(
                            !self.missing[0],
                            TextEdit::multiline(&mut self.left)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(30),
                        );
                        if l.changed() {
                            self.left_dirty = true;
                            edited = true;
                        }
                        let r = cols[1].add_enabled(
                            !self.missing[1],
                            TextEdit::multiline(&mut self.right)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(30),
                        );
                        if r.changed() {
                            self.right_dirty = true;
                            edited = true;
                        }
                    });
                });
            });
            if edited {
                self.recompute();
            }
        } else {
            Panel::left(ui.scope_id().with("txt_map")).exact_size(30.0).resizable(false).show(ui, |ui| self.overview_map(ui, env));
            Panel::bottom(ui.scope_id().with("txt_line")).show(ui, |ui| {
                ui.add_space(2.0);
                self.line_detail(ui, env);
                ui.add_space(2.0);
            });
            if let Some(said) = self.no_difference() {
                Panel::top(ui.scope_id().with("txt_same")).show(ui, |ui| {
                    ui.vertical_centered(|ui| ui.label(egui::RichText::new(said).strong().color(env.pal.accent)));
                });
            }
            egui::CentralPanel::default().show(ui, |ui| self.diff_view(ui, env));
        }

        // apply deferred actions
        if lang_changed {
            self.recompute();
        }
        if let Some((right, crlf)) = eol_req {
            self.set_eol(right, crlf);
        }
        if let Some((right, bom)) = bom_req {
            self.set_bom(right, bom);
        }
        if find_edited {
            self.find_from_selection();
        }
        if let Some(d) = find_req {
            self.find_step(d);
        }
        if goto_req {
            self.go_to_line();
        }
        if swap {
            std::mem::swap(&mut self.left, &mut self.right);
            std::mem::swap(&mut self.left_path, &mut self.right_path);
            std::mem::swap(&mut self.left_dirty, &mut self.right_dirty);
            self.files.swap(0, 1);
            self.bom.swap(0, 1);
            self.lossy.swap(0, 1);
            self.stamp.swap(0, 1);
            self.overwrite_armed.swap(0, 1);
            self.recompute();
        }
        if changed_opts {
            self.recompute();
        }
        if reload {
            self.request_reload();
        }
        if let Some(r) = copy {
            self.copy_hunk(r);
        }
        if let Some(r) = save {
            self.save(r);
        }
        match go {
            Some(1) if self.cur + 1 < self.hunks.len() => self.goto_hunk(self.cur + 1),
            Some(-1) if self.cur > 0 => self.goto_hunk(self.cur - 1),
            _ => {}
        }
    }

    /// The strip at the far left: the whole file squeezed to the window height, left lines on the left half and
    /// right lines on the right half, red for differences and blue for minor ones. The box is what is on screen.
    fn overview_map(&mut self, ui: &mut egui::Ui, env: &Env) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let view = self.view_indices();
        let total = view.len().max(1) as f32;
        let pal = &env.pal;
        let red = Color32::from_rgb(206, 62, 62);
        let p = ui.painter();
        p.rect_filled(rect, 0.0, pal.filler_bg);
        let mid = rect.center().x;
        let lanes = [(rect.left() + 3.0, mid - 1.0), (mid + 1.0, rect.right() - 3.0)];
        let y_of = |pos: usize| rect.top() + rect.height() * pos as f32 / total;
        for h in &self.hunks {
            let a = view.partition_point(|&v| v < h.start);
            let b = view.partition_point(|&v| v < h.end);
            if b <= a {
                continue;
            }
            let rows = &self.rows[h.start..h.end];
            let has = [rows.iter().any(|r| r.left.is_some()), rows.iter().any(|r| r.right.is_some())];
            let col = if rows.iter().all(|r| r.kind == RowKind::Unimportant) { pal.left_band } else { red };
            let (y0, y1) = (y_of(a), y_of(b).max(y_of(a) + 2.0));
            for (lane, (x0, x1)) in lanes.iter().enumerate() {
                if has[lane] {
                    p.rect_filled(Rect::from_min_max(Pos2::new(*x0, y0), Pos2::new(*x1, y1)), 0.0, col);
                }
            }
        }
        if let Some(h) = self.hunks.get(self.cur) {
            let a = view.partition_point(|&v| v < h.start);
            let b = view.partition_point(|&v| v < h.end);
            let r = Rect::from_min_max(Pos2::new(rect.left() + 1.0, y_of(a) - 1.0), Pos2::new(rect.right() - 1.0, y_of(b).max(y_of(a) + 2.0) + 1.0));
            p.rect_stroke(r, 0.0, Stroke::new(1.5, pal.current_outline), StrokeKind::Outside);
        }
        let (first, count) = self.vp;
        if count > 0 {
            let y0 = y_of(first.min(view.len()));
            let y1 = y_of((first + count).min(view.len())).max(y0 + 6.0);
            let r = Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1.min(rect.bottom())));
            p.rect_filled(r, 0.0, Color32::from_white_alpha(if env.dark { 26 } else { 60 }));
            p.rect_stroke(r, 0.0, Stroke::new(1.0, pal.muted), StrokeKind::Inside);
        }
        if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.clicked() || resp.dragged()) {
            if !view.is_empty() {
                let at = (((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0) * total) as usize;
                let top = at.saturating_sub(self.vp.1 / 2);
                self.scroll_to = Some(view[(top + 3).min(view.len() - 1)]);
            }
        }
    }

    /// Both files side by side on aligned rows. Each pane has a narrow margin where a difference starts,
    /// with an arrow that copies it to the other side; changed lines are tinted across the whole row.
    fn diff_view(&mut self, ui: &mut egui::Ui, env: &Env) {
        let font = FontId::monospace(env.font);
        let cw = ui.painter().layout_no_wrap("M".into(), font.clone(), Color32::WHITE).size().x;
        // measured against Beyond Compare: a little under 1.2 times the text size
        let row_h = (env.font * 1.15).floor();
        let view = self.view_indices();
        let pal = &env.pal;
        let divider = 3.0;
        let margin_w = 26.0;
        let num_w = if env.line_numbers { cw * 5.0 + 12.0 } else { 6.0 };
        let total_w = ui.available_width();
        let pane_w = ((total_w - divider) / 2.0).floor().max(160.0);
        let text_w = pane_w - margin_w - num_w;
        let max_scroll = (self.max_chars as f32 * cw + 24.0 - text_w).max(0.0);
        self.hscroll = self.hscroll.clamp(0.0, max_scroll);

        // sideways scrolling: shift + wheel, or a trackpad swipe, over the panes
        if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
            let (d, shift) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers.shift));
            let dx = if d.x != 0.0 { d.x } else if shift { d.y } else { 0.0 };
            self.hscroll = (self.hscroll - dx).clamp(0.0, max_scroll);
        }

        let mut area = ScrollArea::vertical().auto_shrink(false);
        if max_scroll > 0.0 {
            area = area.max_height((ui.available_height() - 24.0).max(60.0));
        }
        if let Some(r) = self.scroll_to.take() {
            let pos = view.iter().position(|&v| v >= r).unwrap_or(0);
            area = area.vertical_scroll_offset((pos as f32 * row_h - row_h * 3.0).max(0.0));
        }
        if std::mem::take(&mut self.follow) {
            if let Some(c) = self.caret {
                let (first, count) = self.vp;
                let pos = self.row_of(c.right, c.at.line).and_then(|r| view.iter().position(|&v| v == r));
                if let Some(pos) = pos.filter(|_| count > 2) {
                    if pos < first + 1 {
                        area = area.vertical_scroll_offset(pos.saturating_sub(1) as f32 * row_h);
                    } else if pos + 2 > first + count {
                        area = area.vertical_scroll_offset((pos + 3).saturating_sub(count) as f32 * row_h);
                    }
                }
                let line = if c.right { &self.rl[c.at.line] } else { &self.ll[c.at.line] };
                let x = caret::drawn_col(line, c.at.col, self.tab[c.right as usize]) as f32 * cw;
                if x < self.hscroll {
                    self.hscroll = (x - cw * 4.0).max(0.0);
                } else if x > self.hscroll + text_w - cw * 2.0 {
                    self.hscroll = (x - text_w + cw * 6.0).min(max_scroll.max(0.0));
                }
            }
        }
        let text_id = ui.make_persistent_id("compare_text");
        let grab = std::mem::take(&mut self.grab_keys);
        let (pressed, down, pointer, shift) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos(), i.modifiers.shift));
        if !down {
            self.selecting = false;
        }
        let visible = ui.available_rect_before_wrap();
        let mut focus_text = grab;
        // where the pointer is in the text: side and place
        let mut hit: Option<(bool, TextPos)> = None;
        let mut double = false;
        let mut triple = false;
        let sel_row = self.sel_row;
        let finding = self.find_open && !self.find_text.is_empty();
        let cur_match = self.find_matches.get(self.find_cur).copied();
        let mut clicked_row: Option<usize> = None;
        let mut copy_req: Option<(usize, bool)> = None;

        let mut row_act: Option<(RowAct, usize, bool)> = None;
        let dark = env.dark;
        let ws = self.show_ws;
        let hscroll = self.hscroll;
        // rows touch, so a difference reads as one block and row numbers times row_h is where a row is
        let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
        let scrolled = area.show_rows(ui, row_h, view.len(), |ui, range| {
            for vi in range {
                let ri = view[vi];
                let row = self.rows[ri];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::click());
                if resp.clicked() {
                    clicked_row = Some(ri);
                }
                let lrect = Rect::from_min_size(rect.min, Vec2::new(pane_w, row_h));
                let rrect = Rect::from_min_size(Pos2::new(lrect.right() + divider, rect.top()), Vec2::new(pane_w, row_h));
                if let Some(p) = resp.interact_pointer_pos() {
                    if resp.secondary_clicked() {
                        self.ctx_target.set((ri, p.x >= rrect.min.x));
                    }
                }
                if let Some(p) = pointer.filter(|p| visible.contains(*p) && p.y >= rect.top() && p.y < rect.bottom()) {
                    // a drag stays on the side it began on
                    let right = match self.caret {
                        Some(c) if self.selecting => c.right,
                        _ => p.x >= rrect.min.x,
                    };
                    let side = if right { rrect } else { lrect };
                    let text_x = side.min.x + margin_w + num_w;
                    let started = pressed && resp.contains_pointer() && p.x >= text_x - 4.0 && p.x < side.max.x;
                    let wanted = started || (self.selecting && down) || (resp.double_clicked() || resp.triple_clicked()) && p.x >= text_x - 4.0;
                    if let Some(i) = (if right { row.right } else { row.left }).filter(|_| wanted) {
                        let line = if right { &self.rl[i] } else { &self.ll[i] };
                        let drawn = ((p.x - text_x + hscroll) / cw).round().max(0.0) as usize;
                        hit = Some((right, TextPos { line: i, col: caret::text_col(line, drawn, self.tab[right as usize]) }));
                        double = resp.double_clicked();
                        triple = resp.triple_clicked();
                        focus_text |= started;
                    }
                }

                // which difference this row belongs to
                let hi = self.hunks.partition_point(|h| h.end <= ri);
                let hunk = self.hunks.get(hi).filter(|h| h.start <= ri).cloned();

                // backgrounds: differences red, ignorable ones blue, and stripes where a side has no line
                let tint = match row.kind {
                    RowKind::Same => None,
                    RowKind::Unimportant => Some(pal.minor_bg),
                    _ => Some(pal.changed_bg),
                };
                let p = ui.painter();
                for (side, has) in [(lrect, row.left.is_some()), (rrect, row.right.is_some())] {
                    if !has {
                        util::hatch(p, side, pal.filler_bg, pal.hatch);
                    } else if let Some(c) = tint {
                        p.rect_filled(side, 0.0, c);
                    }
                }
                // the line in use is ruled off above and below, across both panes
                if ri == sel_row {
                    let s = Stroke::new(1.0, pal.muted.gamma_multiply(0.6));
                    p.line_segment([rect.left_top(), rect.right_top()], s);
                    p.line_segment([rect.left_bottom(), rect.right_bottom()], s);
                }
                // copy arrows in the margins, on the first row of each difference
                if hunk.as_ref().is_some_and(|h| ri == h.start) {
                    for (to_right, side) in [(true, lrect), (false, rrect)] {
                        let b = Rect::from_min_size(Pos2::new(side.min.x + 2.0, side.top() + 1.0), Vec2::new(margin_w - 4.0, row_h - 2.0));
                        let r = ui.interact(b, ui.scope_id().with(("copy", hi, to_right)), Sense::click());
                        let col = if r.hovered() { Color32::WHITE } else { pal.arrow };
                        let c = b.center();
                        let d = if to_right { 1.0 } else { -1.0 };
                        let w = 8.0 * d;
                        let p = ui.painter();
                        p.rect_filled(Rect::from_two_pos(Pos2::new(c.x - w, c.y - 1.5), Pos2::new(c.x + w * 0.2, c.y + 1.5)), 0.0, col);
                        p.add(egui::Shape::convex_polygon(
                            vec![Pos2::new(c.x + w * 0.1, c.y - 5.0), Pos2::new(c.x + w * 1.25, c.y), Pos2::new(c.x + w * 0.1, c.y + 5.0)],
                            col,
                            Stroke::NONE,
                        ));
                        let r = r.on_hover_text(if to_right { "Copy this difference to the right" } else { "Copy this difference to the left" });
                        if r.clicked() {
                            copy_req = Some((hi, to_right));
                        }
                    }
                }

                // a bracket ties together the lines of a difference under its arrow
                if let Some(h) = hunk.as_ref().filter(|h| ri > h.start) {
                    for side in [lrect, rrect] {
                        let x = side.min.x + margin_w / 2.0 - 2.0;
                        let end = if ri + 1 == h.end { side.center().y } else { side.bottom() };
                        let s = Stroke::new(1.0, pal.muted);
                        ui.painter().line_segment([Pos2::new(x, side.top()), Pos2::new(x, end)], s);
                        if ri + 1 == h.end {
                            ui.painter().line_segment([Pos2::new(x, end), Pos2::new(x + 6.0, end)], s);
                        }
                    }
                }

                // line numbers and the text, with the characters that differ picked out in colour
                let inline = self.inline_ranges(row);
                let (text_color, hot) = row_colors(row.kind, ui.visuals().text_color(), pal);
                for (is_right, (side, idx, lines, ranges)) in [(lrect, row.left, &self.ll, inline.0), (rrect, row.right, &self.rl, inline.1)].into_iter().enumerate() {
                    let Some(i) = idx else { continue };
                    let p = ui.painter();
                    if env.line_numbers {
                        p.text(
                            Pos2::new(side.min.x + margin_w + num_w - 8.0, side.center().y),
                            Align2::RIGHT_CENTER,
                            (i + 1).to_string(),
                            FontId::monospace(env.font * 0.85),
                            pal.gutter,
                        );
                    }
                    let clip = Rect::from_min_max(Pos2::new(side.min.x + margin_w + num_w, side.min.y), side.max);
                    let pos = Pos2::new(clip.min.x - hscroll, side.min.y + (row_h - env.font * 1.17) / 2.0);


                    let marks = if finding { find_ranges(&lines[i], &self.find_text, self.find_case) } else { Vec::new() };
                    let mark_bg = if cur_match == Some((ri, is_right == 1)) { pal.arrow } else { pal.arrow.gamma_multiply(0.55) };
                    let lang = self.lang[is_right];
                    let fg: Vec<(Range<usize>, Color32, bool)> = if self.syntax_on && !matches!(row.kind, RowKind::LeftOnly | RowKind::RightOnly) && lang != Lang::Plain {
                        syntax::spans(lang, &lines[i], self.block[is_right].get(i).copied().unwrap_or(false)).0.into_iter().filter_map(|(r, t)| Some((r, syntax::color(t, dark)?, syntax::bold(t)))).collect()
                    } else {
                        Vec::new()
                    };
                    let style = LineStyle { font: &font, color: text_color, hot, mark_bg, fg: &fg, ws, tab: self.tab[is_right], tint_space: false };
                    let g = ui.fonts_mut(|f| f.layout_job(line_job(&lines[i], &ranges, &marks, &style)));
                    let mine = self.caret.filter(|c| c.right == (is_right == 1));
                    let tab = self.tab[is_right];
                    let x_of = |col: usize| pos.x + g.pos_from_cursor(egui::text::CCursor::new(caret::drawn_col(&lines[i], col, tab))).left();
                    if let Some(sel) = mine.and_then(|c| c.selected_in(i, lines[i].chars().count())) {
                        let len = lines[i].chars().count();
                        let x1 = x_of(sel.end.min(len)) + if sel.end > len { cw } else { 0.0 };
                        let r = Rect::from_min_max(Pos2::new(x_of(sel.start), side.min.y), Pos2::new(x1, side.max.y));
                        ui.painter().with_clip_rect(clip).rect_filled(r, 0.0, ui.visuals().selection.bg_fill);
                    }
                    let caret_x = mine.filter(|c| c.at.line == i).map(|c| x_of(c.at.col));
                    ui.painter().with_clip_rect(clip).galley(pos, g.clone(), text_color);
                    if let Some(x) = caret_x {
                        ui.painter().with_clip_rect(clip).line_segment([Pos2::new(x, side.min.y), Pos2::new(x, side.max.y)], Stroke::new(1.5, ui.visuals().text_color()));
                    }
                }
                resp.context_menu(|ui| {
                    let (_, right) = self.ctx_target.get();
                    let mine = if right { row.right } else { row.left };
                    let selection = self.caret.is_some_and(|c| c.selection().is_some());
                    if ui.add_enabled(selection, egui::Button::new("Cut")).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestCut);
                        focus_text = true;
                        ui.close();
                    }
                    if ui.add_enabled(selection, egui::Button::new("Copy")).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestCopy);
                        focus_text = true;
                        ui.close();
                    }
                    if ui.add_enabled(self.caret.is_some(), egui::Button::new("Paste")).clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                        focus_text = true;
                        ui.close();
                    }
                    ui.separator();
                    let to = if right { "Copy line to the left" } else { "Copy line to the right" };
                    if ui.add_enabled(mine.is_some(), egui::Button::new(to)).clicked() {
                        row_act = Some((RowAct::CopyAcross, ri, right));
                        ui.close();
                    }
                    if ui.button("Insert a blank line below").clicked() {
                        row_act = Some((RowAct::InsertBelow, ri, right));
                        ui.close();
                    }
                    if ui.add_enabled(mine.is_some(), egui::Button::new("Delete this line")).clicked() {
                        row_act = Some((RowAct::Delete, ri, right));
                        ui.close();
                    }
                    ui.separator();
                    if ui.add_enabled(mine.is_some(), egui::Button::new("Copy line text")).clicked() {
                        if let Some(l) = mine {
                            ui.ctx().copy_text(if right { self.rl[l].clone() } else { self.ll[l].clone() });
                        }
                        ui.close();
                    }
                });            }
        });
        ui.spacing_mut().item_spacing.y = gap;
        let seen = ((scrolled.state.clamped_offset().y / row_h) as usize, (scrolled.inner_rect.height() / row_h) as usize);
        if seen != self.vp {
            self.vp = seen;
            ui.ctx().request_repaint();
        }
        if max_scroll > 0.0 {
            // one under each side; the two move together, so matching columns stay level
            let (bar, _) = ui.allocate_exact_size(Vec2::new(total_w, 14.0), Sense::hover());
            for (k, id) in ["left_bar", "right_bar"].into_iter().enumerate() {
                let under = Rect::from_min_size(Pos2::new(bar.min.x + k as f32 * (pane_w + divider) + margin_w + num_w, bar.min.y), Vec2::new(text_w, bar.height()));
                scroll_bar(ui, ui.make_persistent_id(id), under, &mut self.hscroll, max_scroll, &env.pal);
            }
        }
        if let Some((right, at)) = hit {
            let line = if right { &self.rl[at.line] } else { &self.ll[at.line] };
            let extend = self.selecting || shift;
            let mut c = match self.caret {
                Some(c) if c.right == right && extend => c,
                _ => Caret::new(right, at),
            };
            if triple {
                c = Caret::new(right, TextPos { col: 0, ..at });
                c.move_to(TextPos { col: line.chars().count(), ..at }, true);
            } else if double {
                let w = caret::word_at(line, at.col);
                c = Caret::new(right, TextPos { col: w.start, ..at });
                c.move_to(TextPos { col: w.end, ..at }, true);
            } else {
                c.move_to(at, extend);
                self.selecting = down;
            }
            self.caret = Some(c);
            self.typing = None;
            self.caret_moved();
            // the click already is in view
            self.follow = self.selecting && pointer.is_some_and(|p| !visible.shrink(row_h).contains(p));
        }
        self.text_keys(ui, text_id, focus_text, seen.1);
        if let Some((act, row, right)) = row_act {
            self.row_action(act, row, right);
        }
        if let Some((h, to_right)) = copy_req {
            self.cur = h;
            self.copy_hunk(to_right);
        } else if let Some(r) = clicked_row {
            self.sel_row = r;
            if let Some(i) = self.hunks.iter().position(|h| h.contains(&r)) {
                self.cur = i;
            }
        }
    }

    /// While there is a cursor, the text takes the keyboard: typing, moving and the clipboard.
    fn text_keys(&mut self, ui: &mut egui::Ui, id: egui::Id, focus: bool, page: usize) {
        if self.caret.is_none() {
            ui.memory_mut(|m| m.surrender_focus(id));
            return;
        }
        ui.interact(Rect::NOTHING, id, Sense::focusable_noninteractive());
        if focus {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if !ui.memory(|m| m.has_focus(id)) {
            return;
        }
        ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
        let events = ui.input(|i| i.events.clone());
        let before = (self.left.len(), self.right.len(), self.caret.map(|c| c.at));
        for ev in &events {
            if let Some(text) = self.caret_event(ev, page) {
                ui.ctx().copy_text(text);
            }
        }
        if before != (self.left.len(), self.right.len(), self.caret.map(|c| c.at)) || !self.pending.is_empty() {
            ui.ctx().request_repaint();
        }
    }

    /// The characters that differ, on each side of a row that has both.
    fn inline_ranges(&self, row: Row) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
        match (row.kind, row.left, row.right) {
            (RowKind::Changed | RowKind::Unimportant, Some(l), Some(r)) => diff::inline_diff(&self.ll[l], &self.rl[r]),
            _ => Default::default(),
        }
    }

    /// The selected line pair in full, with the changed characters marked, under the panes.
    fn line_detail(&self, ui: &mut egui::Ui, env: &Env) {
        let font = FontId::monospace(env.font);
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.spacing_mut().interact_size.y = 0.0;
        let row = self.rows.get(self.sel_row).copied();
        let (color, hot) = row_colors(row.map_or(RowKind::Same, |r| r.kind), ui.visuals().text_color(), &env.pal);
        let ranges = row.map_or_else(Default::default, |r| self.inline_ranges(r));
        for (arrow, idx, lines, ranges) in [
            ("➔", row.and_then(|r| r.left), &self.ll, ranges.0),
            ("⬅", row.and_then(|r| r.right), &self.rl, ranges.1),
        ] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(arrow).color(env.pal.arrow));
                match idx {
                    Some(i) => {
                        let style = LineStyle { font: &font, color, hot, mark_bg: Color32::TRANSPARENT, fg: &[], ws: true, tab: self.tab[(arrow == "⬅") as usize], tint_space: row.is_none_or(|r| r.kind != RowKind::Unimportant) };
                        ui.add(egui::Label::new(line_job(&lines[i], &ranges, &[], &style)).truncate());
                    }
                    None => {
                        ui.label(RichText::new("(no line on this side)").italics().color(env.pal.muted));
                    }
                }
            });
        }
        let no = |i: Option<usize>, n: usize| i.map(|i| format!("{} of {n}", i + 1)).unwrap_or_else(|| "none".into());
        let footer = match row {
            Some(r) => format!("Left line {}   ·   Right line {}   ·   {}", no(r.left, self.ll.len()), no(r.right, self.rl.len()), row_state(r.kind)),
            None => String::new(),
        };
        ui.label(RichText::new(footer).size(11.5).color(env.pal.muted));
    }
}

/// A sideways scroll bar: the thumb's length shows how much of the widest line is in view.
fn scroll_bar(ui: &mut egui::Ui, id: egui::Id, track: Rect, offset: &mut f32, max: f32, pal: &util::Palette) {
    let resp = ui.interact(track, id, Sense::click_and_drag());
    let thumb = (track.width() * track.width() / (track.width() + max)).max(24.0).min(track.width());
    let travel = (track.width() - thumb).max(1.0);
    if let Some(p) = resp.interact_pointer_pos() {
        if resp.drag_started() || resp.clicked() {
            // a press off the thumb brings the thumb to the pointer
            let left = track.min.x + *offset / max * travel;
            if p.x < left || p.x > left + thumb {
                *offset = ((p.x - track.min.x - thumb / 2.0) / travel * max).clamp(0.0, max);
            }
        }
    }
    if resp.dragged() {
        *offset = (*offset + resp.drag_delta().x / travel * max).clamp(0.0, max);
    }
    let p = ui.painter();
    p.rect_filled(track, 3.0, pal.filler_bg);
    let at = Rect::from_min_size(Pos2::new(track.min.x + *offset / max * travel, track.min.y + 2.0), Vec2::new(thumb, track.height() - 4.0));
    let shade = if resp.hovered() || resp.dragged() { pal.muted } else { pal.muted.gamma_multiply(0.6) };
    p.rect_filled(at, 4.0, shade);
}

/// How one line is drawn.
struct LineStyle<'a> {
    font: &'a FontId,
    color: Color32,
    /// Colour of the characters that differ; spaces among them are tinted with it so they can be seen.
    hot: Color32,
    /// Background for find matches.
    mark_bg: Color32,
    /// Foreground colours from syntax colouring.
    fg: &'a [(Range<usize>, Color32, bool)],
    /// Show spaces and tabs as marks.
    ws: bool,
    /// Columns a tab takes.
    tab: usize,
    /// Tint differing spaces; off for minor differences, where the row's colour is enough.
    tint_space: bool,
}

/// One line of code as a layout job: differing characters in their own colour, find matches marked.
fn line_job(text: &str, ranges: &[Range<usize>], marks: &[Range<usize>], st: &LineStyle) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let fmt = |color: Color32, bg: Color32| egui::TextFormat { font_id: st.font.clone(), color, background: bg, ..Default::default() };
    if ranges.is_empty() && marks.is_empty() && st.fg.is_empty() && !st.ws {
        job.append(&text.replace('\t', &" ".repeat(st.tab)), 0.0, fmt(st.color, Color32::TRANSPARENT));
        return job;
    }
    let spaces = " ".repeat(st.tab);
    let arrow = format!("→{}", " ".repeat(st.tab.saturating_sub(1)));
    for (ci, ch) in text.chars().enumerate() {
        let differs = ranges.iter().any(|r| r.contains(&ci));
        let token = st.fg.iter().find(|(r, ..)| r.contains(&ci));
        let color = if differs { st.hot } else { token.map_or(st.color, |t| t.1) };
        let bg = if marks.iter().any(|r| r.contains(&ci)) {
            st.mark_bg
        } else if differs && st.tint_space && ch.is_whitespace() {
            st.hot.gamma_multiply(0.5)
        } else {
            Color32::TRANSPARENT
        };
        let mut buf = [0u8; 4];
        let s: &str = match ch {
            '\t' if st.ws => &arrow,
            '\t' => &spaces,
            ' ' if st.ws => "·",
            _ => ch.encode_utf8(&mut buf),
        };
        let mut format = fmt(color, bg);
        if token.is_some_and(|t| t.2) {
            format.font_id.family = crate::theme::bold_mono();
        }
        job.append(s, 0.0, format);
    }
    job
}

/// Where `needle` occurs in `line`, as ranges of characters.
fn find_ranges(line: &str, needle: &str, case: bool) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let hay: Vec<char> = line.chars().collect();
    let nd: Vec<char> = needle.chars().collect();
    let same = |a: char, b: char| if case { a == b } else { a.to_lowercase().eq(b.to_lowercase()) };
    let mut out = Vec::new();
    let mut i = 0;
    while i + nd.len() <= hay.len() {
        if (0..nd.len()).all(|k| same(hay[i + k], nd[k])) {
            out.push(i..i + nd.len());
            i += nd.len();
        } else {
            i += 1;
        }
    }
    out
}

/// 1234567 as "1,234,567".
fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Joins lines the way the destination file already writes them: its line ends, and a final one if it had one.
fn join_for(dst_text: &str, lines: &[String]) -> String {
    let eol = if dst_text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut joined = lines.join(eol);
    // an empty last line only exists if a line break follows the one before it
    if !lines.is_empty() && (dst_text.ends_with('\n') || dst_text.is_empty() || lines.last().is_some_and(String::is_empty)) {
        joined.push_str(eol);
    }
    joined
}

/// The line ends a text uses, for the information row.
fn eol_name(text: &str) -> &'static str {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    match (crlf > 0, lf > 0) {
        (true, false) => "PC (CRLF)",
        (false, true) => "Unix (LF)",
        (true, true) => "Mixed line ends",
        _ => "",
    }
}

/// The colour of a row's text, and of the characters in it that differ: red for differences that
/// matter, blue for minor ones. A line only one side has is all red.
fn row_colors(kind: RowKind, text: Color32, pal: &util::Palette) -> (Color32, Color32) {
    match kind {
        RowKind::Unimportant => (text, pal.left_band),
        RowKind::LeftOnly | RowKind::RightOnly => (pal.changed_text, pal.changed_text),
        _ => (text, pal.changed_text),
    }
}

fn row_state(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Same => "Same",
        RowKind::Unimportant => "Minor difference",
        RowKind::Changed => "Different",
        RowKind::LeftOnly => "Left only",
        RowKind::RightOnly => "Right only",
    }
}

/// When a file was last changed, as shown under its path.
fn file_when(path: &str) -> String {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok()).map(|t| util::fmt_time(Some(t))).unwrap_or_default()
}
#[cfg(test)]
mod find_tests {
    use super::*;

    fn tab() -> TextTab {
        TextTab::from_text("a\nb\nc\nneedle\n", "a\nB\nc\nx\nneedle\n", DiffOptions::default())
    }

    #[test]
    fn finds_by_character_with_or_without_case() {
        assert_eq!(find_ranges("Foo foo", "FOO", false), vec![0..3, 4..7]);
        assert_eq!(find_ranges("Foo foo", "foo", true), vec![4..7]);
        assert!(find_ranges("abc", "", false).is_empty());
        assert!(find_ranges("ab", "abc", false).is_empty());
    }

    #[test]
    fn steps_through_matches_in_both_files_and_wraps() {
        let mut t = tab();
        t.find_text = "needle".into();
        t.find_from_selection();
        assert_eq!(t.find_matches.len(), 2, "one in each file");
        assert_eq!(t.find_cur, 0);
        t.find_step(1);
        assert_eq!(t.find_cur, 1);
        t.find_step(1);
        assert_eq!(t.find_cur, 0, "wraps round");
        t.find_step(-1);
        assert_eq!(t.find_cur, 1, "and back");
        t.find_text = "nothing like this".into();
        t.find_dirty = true;
        t.find_step(1);
        assert!(t.find_matches.is_empty());
        assert!(t.status.contains("not found"));
    }

    #[test]
    fn go_to_line_uses_the_chosen_files_numbers() {
        let mut t = tab();
        t.goto_text = "4".into();
        t.go_to_line();
        assert_eq!(t.rows[t.sel_row].left, Some(3));
        t.goto_right = true;
        t.goto_text = "5".into();
        t.go_to_line();
        assert_eq!(t.rows[t.sel_row].right, Some(4));
        t.goto_text = "99".into();
        t.go_to_line();
        assert!(t.status.contains("no line 99"));
        t.goto_text = "abc".into();
        t.go_to_line();
        assert!(t.status.contains("line number"));
    }

    #[test]
    fn a_hidden_match_switches_the_view_back_to_all() {
        let mut t = tab();
        t.diffs_only = true;
        t.context_lines = 0;
        t.goto_text = "1".into();
        t.go_to_line();
        assert!(!t.diffs_only, "line 1 is a matching line, hidden by the Diffs view");
    }
}

#[cfg(test)]
mod edit_tests {
    use super::*;

    fn tab() -> TextTab {
        TextTab::from_text("a\r\nb\r\nc\r\n", "a\r\nB\r\nc\r\nx\r\n", DiffOptions::default())
    }

    /// Selects a whole line on the left and types over it.
    fn retype(t: &mut TextTab, line: usize, text: &str) {
        let mut c = Caret::new(false, TextPos { line, col: 0 });
        c.move_to(TextPos { line, col: t.ll[line].chars().count() }, true);
        t.caret = Some(c);
        t.type_text(text, false);
    }

    #[test]
    fn editing_a_line_keeps_line_ends_and_can_be_undone() {
        let mut t = tab();
        retype(&mut t, 1, "bee");
        assert_eq!(t.left, "a\r\nbee\r\nc\r\n");
        assert!(t.left_dirty);
        t.undo_step(false);
        assert_eq!(t.left, "a\r\nb\r\nc\r\n");
        assert!(!t.left_dirty);
        t.undo_step(true);
        assert_eq!(t.left, "a\r\nbee\r\nc\r\n");
    }

    #[test]
    fn row_actions_copy_insert_and_delete() {
        let mut t = tab();
        let changed = t.rows.iter().position(|r| r.kind == RowKind::Changed).unwrap();
        t.row_action(RowAct::CopyAcross, changed, true);
        assert_eq!(t.left, "a\r\nB\r\nc\r\n");
        let extra = t.rows.iter().position(|r| r.kind == RowKind::RightOnly).unwrap();
        t.row_action(RowAct::CopyAcross, extra, true);
        assert_eq!(t.left, "a\r\nB\r\nc\r\nx\r\n");
        t.row_action(RowAct::Delete, extra, false);
        assert_eq!(t.left, "a\r\nB\r\nc\r\n");
        t.row_action(RowAct::InsertBelow, 0, false);
        assert_eq!(t.ll, vec!["a", "", "B", "c"]);
    }

    #[test]
    fn line_ends_and_names() {
        let mut t = tab();
        assert_eq!(t.eol[0], "PC (CRLF)");
        t.set_eol(false, false);
        assert_eq!(t.left, "a\nb\nc\n");
        assert_eq!(t.eol[0], "Unix (LF)");
        assert_eq!(eol_name("a\nb\r\n"), "Mixed line ends");
    }

    #[test]
    fn a_non_utf8_side_is_not_edited() {
        let mut t = tab();
        t.lossy[0] = true;
        retype(&mut t, 0, "z");
        assert_eq!(t.left, "a\r\nb\r\nc\r\n");
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    #[test]
    fn a_missing_side_is_compared_but_never_written() {
        let dir = std::env::temp_dir().join(format!("diffwright-orphan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = dir.join("a.txt").to_string_lossy().into_owned();
        let gone = dir.join("gone.txt").to_string_lossy().into_owned();
        std::fs::write(&there, "one\ntwo\n").unwrap();
        let mut t = TextTab::new(&there, &gone, DiffOptions::default(), false);
        // a file another program has changed is only written over on a second save
        t.left = "mine\n".into();
        t.left_dirty = true;
        t.stamp[0] = None;
        t.save(false);
        assert!(t.left_dirty && std::fs::read_to_string(&there).unwrap() == "one\ntwo\n");
        t.save(false);
        assert!(!t.left_dirty && std::fs::read_to_string(&there).unwrap() == "mine\n");
        std::fs::write(&there, "one\ntwo\n").unwrap();
        let mut t = TextTab::new(&there, &gone, DiffOptions::default(), false);
        assert!(t.missing == [false, true] && t.status.is_empty());
        assert_eq!(t.hunks.len(), 1);
        assert!(!t.writable(true) && t.writable(false));
        t.copy_hunk(true);
        assert!(!t.right_dirty && t.right.is_empty());
        assert!(!std::path::Path::new(&gone).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn inserted_lines_keep_the_indent() {
        let mut t = TextTab::from_text("    a\n", "    a\n", DiffOptions::default());
        t.row_action(RowAct::InsertBelow, 0, false);
        assert_eq!(t.ll[1], "    ");
        t.auto_indent = false;
        t.row_action(RowAct::InsertBelow, 0, false);
        assert_eq!(t.ll[1], "");
    }

    #[test]
    fn says_when_the_two_are_the_same() {
        let mut t = TextTab::from_text("a\nb\n", "a\nb\n", DiffOptions::default());
        assert_eq!(t.no_difference(), Some("The two sides are identical"));
        t.right = "a\r\nb\r\n".into();
        t.recompute();
        assert!(t.no_difference().unwrap().contains("not exactly the same"));
        t.right = "a\nc\n".into();
        t.recompute();
        assert_eq!(t.no_difference(), None);
        assert_eq!(TextTab::from_text("", "", DiffOptions::default()).no_difference(), None);
        // two folders cannot be read as files
        let dir = std::env::temp_dir().display().to_string();
        assert_eq!(TextTab::new(&dir, &dir, DiffOptions::default(), false).no_difference(), None);
    }

    #[test]
    fn status_bar_cells() {
        let mut t = TextTab::from_text("a\nb\n", "a\nB\n", DiffOptions::default());
        let c = t.status_cells();
        assert_eq!(c[0], "1 difference section(s)");
        assert_eq!(c[1], "Section 1 of 1");
        assert!(c.contains(&"Browse".to_string()));
        t.caret = Some(Caret::new(false, TextPos::default()));
        assert!(t.status_cells().contains(&"Insert".to_string()));
        let same = TextTab::from_text("a\n", "a\n", DiffOptions::default());
        assert_eq!(same.status_cells()[0], "No differences");
    }
}
