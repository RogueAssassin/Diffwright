//! Side-by-side text comparison with in-line highlights, hunk copying and editing.

use crate::diff::{self, DiffOptions, Row, RowKind};
use crate::util;
use crate::{Cmd, Env, Info};
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Panel, Pos2, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Vec2, text::LayoutJob,
};
use std::ops::Range;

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
    /// Lines of context kept around each difference in "Diffs only" view.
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
            context_lines: 2,
            edit_mode: false,
            left_dirty: false,
            right_dirty: false,
            status: String::new(),
            scroll_to: None,
            files: Default::default(),
            bom: [false; 2],
            lossy: [false; 2],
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
        t.recompute();
        t
    }

    pub fn title(&self) -> String {
        let l = if self.left_path.is_empty() { "Left".into() } else { util::file_name(&self.left_path) };
        let r = if self.right_path.is_empty() { "Right".into() } else { util::file_name(&self.right_path) };
        format!("{l} ↔ {r}")
    }

    fn reload_both(&mut self) {
        self.status.clear();
        for side in 0..2 {
            let path = if side == 0 { self.left_path.clone() } else { self.right_path.clone() };
            if path.is_empty() {
                continue;
            }
            match util::read_text_file(&path) {
                Ok(f) => {
                    self.files[side] = path;
                    self.bom[side] = f.bom;
                    self.lossy[side] = f.lossy;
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
        self.recompute();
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
        let name = |p: &str| if p.is_empty() { "Not from a file".to_string() } else { p.to_string() };
        vec![
            ("Left file", name(&self.files[0])),
            ("Right file", name(&self.files[1])),
            ("Differences", self.hunks.len().to_string()),
            ("Lines", format!("{} left, {} right", self.ll.len(), self.rl.len())),
            ("Matching", format!("{} same, {} unimportant", st.same, st.unimportant)),
            ("Differing", format!("{} changed, {} left only, {} right only", st.changed, st.left_only, st.right_only)),
        ]
    }

    pub fn status_line(&self) -> String {
        let mut s = match self.hunks.len() {
            0 => "No differences with the current rules".to_string(),
            n => format!("Difference {} of {n}", self.cur + 1),
        };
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
        self.hunks = diff::hunks(&self.rows);
        self.max_chars = l
            .iter()
            .chain(r.iter())
            .map(|s| s.chars().count() + s.matches('\t').count() * 3)
            .max()
            .unwrap_or(0);
        self.ll = l.iter().map(|s| s.to_string()).collect();
        self.rl = r.iter().map(|s| s.to_string()).collect();
        if self.cur >= self.hunks.len() {
            self.cur = self.hunks.len().saturating_sub(1);
        }
    }

    fn goto_hunk(&mut self, i: usize) {
        if self.hunks.is_empty() {
            return;
        }
        self.cur = i.min(self.hunks.len() - 1);
        self.scroll_to = Some(self.hunks[self.cur].start);
    }

    /// Copy the current difference from one side to the other.
    fn copy_hunk(&mut self, to_right: bool) {
        let Some(h) = self.hunks.get(self.cur).cloned() else { return };
        if self.lossy[if to_right { 0 } else { 1 }] {
            self.status = "That side is not UTF-8 text, so copying from it would damage characters".into();
            return;
        }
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
        match util::write_text_file(path, text, self.bom[side]) {
            Ok(()) => {
                self.status = format!("Saved {}", util::file_name(path));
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

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env) {
        let mut changed_opts = false;
        let mut reload = false;
        let mut copy: Option<bool> = None;
        let mut save: Option<bool> = None;
        let mut go: Option<isize> = None;
        let mut swap = false;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Next => go = Some(1),
                Cmd::Prev => go = Some(-1),
                Cmd::Copy(to_right) => copy = Some(to_right),
                Cmd::Swap => swap = true,
                Cmd::Reload => reload = true,
                Cmd::Save(right) => save = Some(right),
                Cmd::DiffsOnly => self.diffs_only = !self.diffs_only,
                Cmd::EditMode => self.edit_mode = !self.edit_mode,
            }
        }
        Panel::top(ui.scope_id().with("txt_top")).show(ui, |ui| {
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                for (idx, col) in cols.iter_mut().enumerate() {
                    let right = idx == 1;
                    col.horizontal(|ui| {
                        let w = (ui.available_width() - 175.0).max(60.0);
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
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("◀ Prev").on_hover_text("Previous difference (F7 / Alt+Up)").clicked() {
                    go = Some(-1);
                }
                if ui.button("Next ▶").on_hover_text("Next difference (F8 / Alt+Down)").clicked() {
                    go = Some(1);
                }
                ui.separator();
                if ui.button("Copy to right ▶").on_hover_text("Make the right side match the left for this difference").clicked() {
                    copy = Some(true);
                }
                if ui.button("◀ Copy to left").on_hover_text("Make the left side match the right for this difference").clicked() {
                    copy = Some(false);
                }
                ui.separator();
                ui.menu_button("Rules ▾", |ui| {
                    changed_opts |= ui
                        .checkbox(&mut self.opts.ignore_unimportant, "Ignore unimportant differences")
                        .on_hover_text("Treats unimportant differences as same")
                        .changed();
                    ui.add_enabled_ui(self.opts.ignore_unimportant, |ui| {
                        changed_opts |= ui.checkbox(&mut self.opts.ignore_case, "Case").changed();
                        changed_opts |= ui.checkbox(&mut self.opts.ignore_edge_ws, "Edge spaces").changed();
                        changed_opts |= ui.checkbox(&mut self.opts.ignore_all_ws, "All spaces").changed();
                        changed_opts |= ui.checkbox(&mut self.opts.ignore_blank_lines, "Blank lines").changed();
                    });
                    ui.separator();
                    changed_opts |= ui.checkbox(&mut self.patience, "Patience algorithm").on_hover_text("Often reads better for code").changed();
                });                ui.separator();
                ui.checkbox(&mut self.diffs_only, "Diffs only");
                if self.diffs_only {
                    ui.add(egui::DragValue::new(&mut self.context_lines).range(0..=50).suffix(" context lines"));
                }
                ui.checkbox(&mut self.edit_mode, "Edit");
                if ui.button("Swap").clicked() {
                    swap = true;
                }
                if ui.button("Reload").on_hover_text("F5").clicked() {
                    reload = true;
                }
            });
            ui.add_space(2.0);
        });

        if self.edit_mode {
            let mut edited = false;
            egui::CentralPanel::default().show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.columns(2, |cols| {
                        let l = cols[0].add(
                            TextEdit::multiline(&mut self.left)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(30),
                        );
                        if l.changed() {
                            self.left_dirty = true;
                            edited = true;
                        }
                        let r = cols[1].add(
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
            let n = self.hunks.len();
            Panel::right(ui.scope_id().with("txt_map")).exact_size(16.0).resizable(false).show(ui, |ui| {
                let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 0.0, env.pal.filler_bg);
                let total = self.rows.len().max(1) as f32;
                for (i, h) in self.hunks.iter().enumerate() {
                    let y0 = rect.top() + rect.height() * h.start as f32 / total;
                    let y1 = (rect.top() + rect.height() * h.end as f32 / total).max(y0 + 3.0);
                    let col = match self.rows[h.start].kind {
                        RowKind::LeftOnly => env.pal.left_band,
                        RowKind::RightOnly => env.pal.right_band,
                        _ => env.pal.changed_band,
                    };
                    let r = Rect::from_min_max(Pos2::new(rect.left() + 2.0, y0), Pos2::new(rect.right() - 2.0, y1));
                    p.rect_filled(r, 1.0, col);
                    if i == self.cur {
                        p.rect_stroke(r.expand(1.0), 1.0, Stroke::new(1.5, env.pal.current_outline), StrokeKind::Outside);
                    }
                }
                if let Some(pos) = resp.interact_pointer_pos() {
                    if resp.clicked() && n > 0 {
                        let row = ((pos.y - rect.top()) / rect.height() * total) as usize;
                        let idx = self
                            .hunks
                            .iter()
                            .position(|h| h.end > row)
                            .unwrap_or(n - 1);
                        self.goto_hunk(idx);
                    }
                }
            });
            egui::CentralPanel::default().show(ui, |ui| self.diff_view(ui, env));
        }

        // apply deferred actions
        if swap {
            std::mem::swap(&mut self.left, &mut self.right);
            std::mem::swap(&mut self.left_path, &mut self.right_path);
            std::mem::swap(&mut self.left_dirty, &mut self.right_dirty);
            self.files.swap(0, 1);
            self.bom.swap(0, 1);
            self.lossy.swap(0, 1);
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

    /// Both files side by side on aligned rows, with a gutter between them that shows each
    /// difference as a band and lets you copy it either way.
    fn diff_view(&mut self, ui: &mut egui::Ui, env: &Env) {
        let font = FontId::monospace(env.font);
        let cw = ui.painter().layout_no_wrap("M".into(), font.clone(), Color32::WHITE).size().x;
        let row_h = (env.font * 1.45).ceil();
        let view = self.view_indices();
        let pal = &env.pal;
        let gutter_w = 50.0;
        let num_w = if env.line_numbers { cw * 5.0 + 16.0 } else { 10.0 };
        let total_w = ui.available_width();
        let pane_w = ((total_w - gutter_w) / 2.0).floor().max(120.0);
        let text_w = pane_w - num_w;
        let max_scroll = (self.max_chars as f32 * cw + 24.0 - text_w).max(0.0);
        self.hscroll = self.hscroll.clamp(0.0, max_scroll);

        // sideways scrolling: shift + wheel, or a trackpad swipe, over the panes
        let over = ui.rect_contains_pointer(ui.available_rect_before_wrap());
        if over {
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
        let cur_range = self.hunks.get(self.cur).cloned();
        let mut clicked_row: Option<usize> = None;
        let mut copy_req: Option<(usize, bool)> = None;
        let hscroll = self.hscroll;
        area.show_rows(ui, row_h, view.len(), |ui, range| {
            for vi in range {
                let ri = view[vi];
                let row = self.rows[ri];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::click());
                if resp.clicked() {
                    clicked_row = Some(ri);
                }
                let p = ui.painter();
                let lrect = Rect::from_min_size(rect.min, Vec2::new(pane_w, row_h));
                let grect = Rect::from_min_size(Pos2::new(lrect.right(), rect.top()), Vec2::new(gutter_w, row_h));
                let rrect = Rect::from_min_size(Pos2::new(grect.right(), rect.top()), Vec2::new(pane_w, row_h));

                // which difference this row belongs to
                let hi = self.hunks.partition_point(|h| h.end <= ri);
                let hunk = self.hunks.get(hi).filter(|h| h.start <= ri);
                let in_cur = hunk.is_some() && cur_range.as_ref() == hunk;

                // backgrounds; a side with no line here gets stripes
                let (lbg, rbg) = match row.kind {
                    RowKind::Same => (None, None),
                    RowKind::Unimportant => (Some(pal.filler_bg), Some(pal.filler_bg)),
                    RowKind::Changed => (Some(pal.changed_bg), Some(pal.changed_bg)),
                    RowKind::LeftOnly => (Some(pal.left_only_bg), None),
                    RowKind::RightOnly => (None, Some(pal.right_only_bg)),
                };
                for (side, fill, has) in [(lrect, lbg, row.left.is_some()), (rrect, rbg, row.right.is_some())] {
                    if !has {
                        util::hatch(p, side, pal.filler_bg, pal.hatch);
                    } else if let Some(c) = fill {
                        p.rect_filled(side, 0.0, c);
                    }
                }

                // the change gutter: a band joining the two sides
                if let Some(h) = hunk {
                    let band = match self.rows[h.start].kind {
                        RowKind::LeftOnly => pal.left_band,
                        RowKind::RightOnly => pal.right_band,
                        _ => pal.changed_band,
                    };
                    p.rect_filled(grect, 0.0, band.gamma_multiply(if in_cur { 0.42 } else { 0.22 }));
                    p.rect_filled(Rect::from_min_size(grect.min, Vec2::new(3.0, row_h)), 0.0, band);
                    p.rect_filled(Rect::from_min_size(Pos2::new(grect.right() - 3.0, grect.top()), Vec2::new(3.0, row_h)), 0.0, band);
                    // the current difference is framed across both panes
                    if in_cur {
                        let s = Stroke::new(1.5, pal.current_outline);
                        if ri == h.start {
                            p.line_segment([rect.left_top(), rect.right_top()], s);
                        }
                        if ri + 1 == h.end {
                            p.line_segment([rect.left_bottom(), rect.right_bottom()], s);
                        }
                    }
                    // copy arrows, on the first row of the difference
                    if ri == h.start {
                        for (to_right, x) in [(true, grect.left() + 5.0), (false, grect.right() - 5.0 - 20.0)] {
                            let b = Rect::from_min_size(Pos2::new(x, grect.top() + 2.0), Vec2::new(20.0, row_h - 4.0));
                            let r = ui.interact(b, ui.scope_id().with(("copy", hi, to_right)), Sense::click());
                            let fill = if r.hovered() { band } else { band.gamma_multiply(0.75) };
                            p.rect_filled(b, 4.0, fill);
                            let c = b.center();
                            let d = if to_right { 1.0 } else { -1.0 };
                            p.add(egui::Shape::convex_polygon(
                                vec![Pos2::new(c.x - 3.0 * d, c.y - 4.0), Pos2::new(c.x + 3.5 * d, c.y), Pos2::new(c.x - 3.0 * d, c.y + 4.0)],
                                Color32::WHITE,
                                Stroke::NONE,
                            ));
                            let r = r.on_hover_text(if to_right { "Copy this difference to the right" } else { "Copy this difference to the left" });
                            if r.clicked() {
                                copy_req = Some((hi, to_right));
                            }
                        }
                    }
                }

                // line numbers, with a thin marker beside changed lines
                let inline = if row.kind == RowKind::Changed {
                    diff::inline_diff(&self.ll[row.left.unwrap()], &self.rl[row.right.unwrap()])
                } else {
                    (vec![], vec![])
                };
                let text_color = ui.visuals().text_color();
                for (side, idx, lines, ranges, marker) in [
                    (lrect, row.left, &self.ll, inline.0, pal.left_band),
                    (rrect, row.right, &self.rl, inline.1, pal.right_band),
                ] {
                    let Some(i) = idx else { continue };
                    if hunk.is_some() && row.kind != RowKind::Same && row.kind != RowKind::Unimportant {
                        let m = if row.kind == RowKind::Changed { pal.changed_band } else { marker };
                        p.rect_filled(Rect::from_min_size(side.min, Vec2::new(3.0, row_h)), 0.0, m);
                    }
                    if env.line_numbers {
                        p.text(Pos2::new(side.min.x + num_w - 8.0, side.center().y), Align2::RIGHT_CENTER, (i + 1).to_string(), FontId::monospace(env.font * 0.85), pal.gutter);
                    }
                    let clip = Rect::from_min_max(Pos2::new(side.min.x + num_w, side.min.y), side.max);
                    let pt = p.with_clip_rect(clip);
                    let pos = Pos2::new(clip.min.x - hscroll, side.min.y + (row_h - env.font * 1.2) / 2.0);
                    let color = if row.kind == RowKind::Unimportant { pal.muted } else { text_color };
                    if ranges.is_empty() {
                        let g = p.layout_no_wrap(lines[i].replace('\t', "    "), font.clone(), color);
                        pt.galley(pos, g, color);
                    } else {
                        let mut job = LayoutJob::default();
                        job.wrap.max_width = f32::INFINITY;
                        for (ci, ch) in lines[i].chars().enumerate() {
                            let hot = ranges.iter().any(|r| r.contains(&ci));
                            let mut buf = [0u8; 4];
                            let s: &str = if ch == '\t' { "    " } else { ch.encode_utf8(&mut buf) };
                            job.append(
                                s,
                                0.0,
                                egui::TextFormat {
                                    font_id: font.clone(),
                                    color,
                                    background: if hot { pal.changed_strong } else { Color32::TRANSPARENT },
                                    ..Default::default()
                                },
                            );
                        }
                        let g = ui.fonts_mut(|f| f.layout_job(job));
                        pt.galley(pos, g, color);
                    }
                }
            }
        });
        if max_scroll > 0.0 {
            ui.spacing_mut().slider_width = (total_w - 24.0).max(80.0);
            ui.add(egui::Slider::new(&mut self.hscroll, 0.0..=max_scroll).show_value(false));
        }
        if let Some((h, to_right)) = copy_req {
            self.cur = h;
            self.copy_hunk(to_right);
        } else if let Some(r) = clicked_row {
            if let Some(i) = self.hunks.iter().position(|h| h.contains(&r)) {
                self.cur = i;
            }
        }
    }
}
