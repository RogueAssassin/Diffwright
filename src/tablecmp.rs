//! Table Compare: two delimited files side by side, cell by cell.

use crate::chrome;
use crate::table::{self, Comparison, RowKind, TableOpts, DELIMITERS};
use crate::util;
use crate::{Action, Cmd, Env, Info};
use eframe::egui::{self, Align2, Color32, FontId, Key, Panel, Pos2, Rect, ScrollArea, Sense, TextEdit, Vec2};

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const NUM_CHARS: f32 = 6.0;
const GUTTER: f32 = 22.0;

pub struct TableTab {
    pub left_path: String,
    pub right_path: String,
    texts: [String; 2],
    tables: [Vec<Vec<String>>; 2],
    /// None: work it out from the file.
    delim: Option<char>,
    used_delim: char,
    opts: TableOpts,
    key: Option<String>,
    cmp: Comparison,
    diffs_only: bool,
    /// Rows of `cmp` that are shown.
    visible: Vec<usize>,
    /// Positions in `visible` of the rows that differ.
    diff_at: Vec<usize>,
    cur: usize,
    scroll_to: Option<usize>,
    col_chars: Vec<f32>,
    status: String,
    pending: Vec<Cmd>,
}

fn load(path: &str) -> Result<String, String> {
    if path.is_empty() {
        return Ok(String::new());
    }
    let len = std::fs::metadata(path)
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { format!("File not found: {path}") } else { format!("{path}: {e}") })?
        .len();
    if len > MAX_BYTES {
        return Err(format!("{path}: larger than {} MB", MAX_BYTES / 1024 / 1024));
    }
    std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("{path}: {e}"))
}

impl TableTab {
    pub fn new(left: &str, right: &str, opts: TableOpts) -> Self {
        let mut t = Self {
            left_path: left.into(),
            right_path: right.into(),
            texts: Default::default(),
            tables: Default::default(),
            delim: None,
            used_delim: ',',
            opts,
            key: None,
            cmp: Comparison::default(),
            diffs_only: false,
            visible: Vec::new(),
            diff_at: Vec::new(),
            cur: 0,
            scroll_to: None,
            col_chars: Vec::new(),
            status: String::new(),
            pending: Vec::new(),
        };
        t.reload();
        t
    }

    pub fn from_text(l: &str, r: &str, opts: TableOpts) -> Self {
        let mut t = Self::new("", "", opts);
        t.texts = [l.to_string(), r.to_string()];
        t.reparse();
        t
    }

    pub fn title(&self) -> String {
        let n = |p: &str, d: &str| if p.is_empty() { d.to_string() } else { util::file_name(p) };
        format!("{} ↔ {} (table)", n(&self.left_path, "Left"), n(&self.right_path, "Right"))
    }

    fn reload(&mut self) {
        self.status.clear();
        for (i, p) in [self.left_path.clone(), self.right_path.clone()].iter().enumerate() {
            match load(p) {
                Ok(s) => self.texts[i] = s,
                Err(e) => {
                    self.texts[i].clear();
                    self.status = e;
                }
            }
        }
        self.reparse();
    }

    fn reparse(&mut self) {
        self.used_delim = self.delim.unwrap_or_else(|| {
            let first = if self.texts[0].trim().is_empty() { &self.texts[1] } else { &self.texts[0] };
            table::detect_delimiter(first)
        });
        for i in 0..2 {
            self.tables[i] = table::parse(&self.texts[i], self.used_delim);
        }
        self.recompute();
    }

    fn recompute(&mut self) {
        self.cmp = table::compare(&self.tables[0], &self.tables[1], &self.opts, self.key.as_deref());
        if self.key.as_ref().is_some_and(|k| !self.key_choices().contains(k)) {
            self.key = None;
            self.cmp = table::compare(&self.tables[0], &self.tables[1], &self.opts, None);
        }
        self.refilter();
        self.col_chars = self
            .cmp
            .columns
            .iter()
            .map(|c| {
                let mut w = c.name.chars().count();
                for row in self.cmp.rows.iter().take(500) {
                    for (t, i, col) in [(0, row.left, c.left), (1, row.right, c.right)] {
                        if let Some(s) = i.zip(col).and_then(|(i, col)| self.tables[t].get(i).and_then(|r| r.get(col))) {
                            w = w.max(s.chars().count());
                        }
                    }
                }
                w.clamp(4, 32) as f32
            })
            .collect();
        self.cur = 0;
        self.scroll_to = self.diff_at.first().copied();
    }

    fn refilter(&mut self) {
        self.visible = (0..self.cmp.rows.len()).filter(|&i| !self.diffs_only || self.cmp.rows[i].kind != RowKind::Same).collect();
        self.diff_at = (0..self.visible.len()).filter(|&v| self.cmp.rows[self.visible[v]].kind != RowKind::Same).collect();
        self.cur = self.cur.min(self.diff_at.len().saturating_sub(1));
    }

    /// Columns both tables have: the ones rows can be matched on.
    fn key_choices(&self) -> Vec<String> {
        self.cmp.columns.iter().filter(|c| c.left.is_some() && c.right.is_some()).map(|c| c.name.clone()).collect()
    }

    fn goto(&mut self, i: usize) {
        if self.diff_at.is_empty() {
            return;
        }
        self.cur = i.min(self.diff_at.len() - 1);
        self.scroll_to = Some(self.diff_at[self.cur]);
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let name = |p: &str| if p.is_empty() { "Not chosen".to_string() } else { p.to_string() };
        let delim = DELIMITERS.iter().find(|d| d.0 == self.used_delim).map(|d| d.1).unwrap_or("Other");
        let rows = |t: &Vec<Vec<String>>| t.len().saturating_sub(usize::from(self.opts.header));
        vec![
            ("Left file", name(&self.left_path)),
            ("Right file", name(&self.right_path)),
            ("Rows", format!("{} left, {} right", rows(&self.tables[0]), rows(&self.tables[1]))),
            ("Columns", format!("{} in all", self.cmp.columns.len())),
            ("Delimiter", delim.to_string()),
            ("Differing rows", self.diff_at.len().to_string()),
            ("Differing cells", self.cmp.changed_cells.to_string()),
        ]
    }

    pub fn status_line(&self) -> String {
        let (ch, lo, ro) = (self.cmp.count(RowKind::Changed), self.cmp.count(RowKind::LeftOnly), self.cmp.count(RowKind::RightOnly));
        let mut s = if ch + lo + ro == 0 {
            "No differences".to_string()
        } else {
            format!("{} differing rows ({ch} changed, {lo} left only, {ro} right only), row {} of {}", ch + lo + ro, self.cur + 1, self.diff_at.len())
        };
        if !self.status.is_empty() {
            s.push_str("   ·   ");
            s.push_str(&self.status);
        }
        s
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, go: &mut Option<isize>, reload: &mut bool, again: &mut bool, reparse: &mut bool) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("◀ Prev").clicked() {
                *go = Some(-1);
            }
            if ui.button("Next ▶").clicked() {
                *go = Some(1);
            }
            if ui.selectable_label(self.diffs_only, "Diffs").on_hover_text("Show only rows that differ").clicked() {
                self.diffs_only = !self.diffs_only;
                self.refilter();
                self.scroll_to = self.diff_at.get(self.cur).copied();
            }
            ui.separator();
            *again |= ui.checkbox(&mut self.opts.header, "Header row").on_hover_text("The first row names the columns, which are matched by name").changed();
            let label = match self.delim {
                None => "Auto".to_string(),
                Some(c) => DELIMITERS.iter().find(|d| d.0 == c).map(|d| d.1.to_string()).unwrap_or_default(),
            };
            egui::ComboBox::from_id_salt("table_delim").selected_text(format!("Delimiter: {label}")).show_ui(ui, |ui| {
                *reparse |= ui.selectable_value(&mut self.delim, None, "Auto").changed();
                for (c, n) in DELIMITERS {
                    *reparse |= ui.selectable_value(&mut self.delim, Some(c), n).changed();
                }
            });
            let key_label = self.key.clone().unwrap_or_else(|| "none".into());
            egui::ComboBox::from_id_salt("table_key").selected_text(format!("Match rows by: {key_label}")).show_ui(ui, |ui| {
                *again |= ui.selectable_value(&mut self.key, None, "Line rows up like text").changed();
                for name in self.key_choices() {
                    *again |= ui.selectable_value(&mut self.key, Some(name.clone()), name).changed();
                }
            });
            ui.separator();
            *again |= ui.checkbox(&mut self.opts.trim, "Trim").on_hover_text("Ignore spaces around values").changed();
            *again |= ui.checkbox(&mut self.opts.ignore_case, "Case").on_hover_text("Ignore upper and lower case").changed();
            *again |= ui.checkbox(&mut self.opts.numeric, "Numbers").on_hover_text("1, 1.0 and 1e0 are the same value").changed();
            ui.separator();
            if ui.button("Reload").clicked() {
                *reload = true;
            }
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        let (mut reload, mut again, mut reparse) = (false, false, false);
        let mut go: Option<isize> = None;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Next => go = Some(1),
                Cmd::Prev => go = Some(-1),
                Cmd::Reload => reload = true,
                Cmd::DiffsOnly => {
                    self.diffs_only = !self.diffs_only;
                    self.refilter();
                }
                Cmd::Swap => {
                    std::mem::swap(&mut self.left_path, &mut self.right_path);
                    self.texts.swap(0, 1);
                    self.tables.swap(0, 1);
                    again = true;
                }
                _ => {}
            }
        }
        Panel::top(ui.scope_id().with("table_top")).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                chrome::session_buttons(ui, env, actions, chrome::recent_of("table", &self.left_path, &self.right_path, ""));
            });
            ui.columns(2, |cols| {
                for (idx, col) in cols.iter_mut().enumerate() {
                    col.horizontal(|ui| {
                        let w = (ui.available_width() - 80.0).max(60.0);
                        let path = if idx == 1 { &mut self.right_path } else { &mut self.left_path };
                        let resp = ui.add(TextEdit::singleline(path).desired_width(w).hint_text("File path"));
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            reload = true;
                        }
                        if ui.button("Browse…").clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter("Tables", &["csv", "tsv", "tab", "psv", "txt"]).add_filter("All files", &["*"]).pick_file() {
                                *path = p.to_string_lossy().into_owned();
                                reload = true;
                            }
                        }
                    });
                }
            });
            self.toolbar(ui, &mut go, &mut reload, &mut again, &mut reparse);
            ui.add_space(2.0);
        });
        egui::CentralPanel::default().show(ui, |ui| self.grid(ui, env));
        if reload {
            self.reload();
        } else if reparse {
            self.reparse();
        } else if again {
            self.recompute();
        }
        match go {
            Some(1) if self.cur + 1 < self.diff_at.len() => self.goto(self.cur + 1),
            Some(-1) if self.cur > 0 => self.goto(self.cur - 1),
            _ => {}
        }
        if go.is_some() || reload || reparse || again {
            ui.ctx().request_repaint();
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui, env: &Env) {
        let font = FontId::monospace(env.font);
        let cw = ui.painter().layout_no_wrap("M".into(), font.clone(), Color32::WHITE).size().x;
        let row_h = (env.font * 1.5).ceil();
        let num_w = cw * NUM_CHARS;
        let col_w: Vec<f32> = self.col_chars.iter().map(|c| (c + 1.5) * cw).collect();
        let pane_w: f32 = col_w.iter().sum();
        let total = (num_w + pane_w) * 2.0 + GUTTER + 10.0;
        let mut area = ScrollArea::both().auto_shrink(false);
        if let Some(v) = self.scroll_to.take() {
            // one row is the header's place
            let stride = row_h + ui.spacing().item_spacing.y;
            area = area.vertical_scroll_offset(((v + 1) as f32 * stride - stride * 3.0).max(0.0));
        }
        let cur_row = self.diff_at.get(self.cur).map(|&v| self.visible[v]);
        let origin = std::cell::Cell::new(None::<f32>);
        let tc = ui.visuals().text_color();
        let out = area.show_rows(ui, row_h, self.visible.len() + 1, |ui, range| {
            ui.set_min_width(total);
            for slot in range {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::hover());
                origin.set(Some(rect.min.x));
                let Some(vi) = slot.checked_sub(1) else { continue };
                let ri = self.visible[vi];
                let row = &self.cmp.rows[ri];
                let p = ui.painter();
                let band = match row.kind {
                    RowKind::Same => None,
                    RowKind::Changed => Some(env.pal.changed_band),
                    RowKind::LeftOnly => Some(env.pal.left_band),
                    RowKind::RightOnly => Some(env.pal.right_band),
                };
                let x_left = rect.min.x;
                let x_right = rect.min.x + num_w + pane_w + GUTTER;
                if let Some(b) = band {
                    let g = Rect::from_min_size(Pos2::new(x_left + num_w + pane_w, rect.min.y), Vec2::new(GUTTER, row_h));
                    p.rect_filled(g, 0.0, b.gamma_multiply(if cur_row == Some(ri) { 0.42 } else { 0.22 }));
                    p.rect_filled(Rect::from_min_size(g.min, Vec2::new(3.0, row_h)), 0.0, b);
                    p.rect_filled(Rect::from_min_size(Pos2::new(g.right() - 3.0, g.top()), Vec2::new(3.0, row_h)), 0.0, b);
                }
                if cur_row == Some(ri) {
                    let s = egui::Stroke::new(1.5, env.pal.current_outline);
                    p.line_segment([rect.left_top(), rect.right_top()], s);
                    p.line_segment([rect.left_bottom(), rect.right_bottom()], s);
                }
                for (side, x0) in [(0usize, x_left), (1, x_right)] {
                    let idx = if side == 0 { row.left } else { row.right };
                    let pane = Rect::from_min_size(Pos2::new(x0 + num_w, rect.min.y), Vec2::new(pane_w, row_h));
                    let missing_row = idx.is_none();
                    match row.kind {
                        RowKind::Changed => {
                            p.rect_filled(pane, 0.0, env.pal.changed_bg);
                        }
                        RowKind::LeftOnly if side == 0 => {
                            p.rect_filled(pane, 0.0, env.pal.left_only_bg);
                        }
                        RowKind::RightOnly if side == 1 => {
                            p.rect_filled(pane, 0.0, env.pal.right_only_bg);
                        }
                        _ => {}
                    }
                    if missing_row {
                        util::hatch(p, pane, env.pal.filler_bg, env.pal.hatch);
                        continue;
                    }
                    if let Some(i) = idx {
                        p.text(Pos2::new(x0 + num_w - cw * 0.8, rect.center().y), Align2::RIGHT_CENTER, (i + 1).to_string(), font.clone(), env.pal.gutter);
                    }
                    let mut x = pane.min.x;
                    for (ci, c) in self.cmp.columns.iter().enumerate() {
                        let cell = Rect::from_min_size(Pos2::new(x, rect.min.y), Vec2::new(col_w[ci], row_h));
                        x += col_w[ci];
                        let col = if side == 0 { c.left } else { c.right };
                        let Some(col) = col else {
                            util::hatch(p, cell, env.pal.filler_bg, env.pal.hatch);
                            continue;
                        };
                        if row.diff.get(ci).copied().unwrap_or(false) {
                            p.rect_filled(cell.shrink2(Vec2::new(0.0, 1.0)), 2.0, env.pal.changed_strong);
                        }
                        let text = idx.and_then(|i| self.tables[side].get(i)).and_then(|r| r.get(col)).map(|s| s.as_str()).unwrap_or("");
                        let shown = if text.contains(['\n', '\r']) { text.replace(['\r', '\n'], "⏎") } else { text.to_string() };
                        p.with_clip_rect(cell).text(Pos2::new(cell.min.x + cw * 0.5, rect.center().y), Align2::LEFT_CENTER, shown, font.clone(), tc);
                    }
                }
            }
        });
        // the header stays at the top of the view while the rows scroll under it
        if let Some(ox) = origin.get() {
            let view = out.inner_rect;
            let bar = Rect::from_min_size(view.min, Vec2::new(view.width(), row_h));
            let p = ui.painter().with_clip_rect(bar);
            p.rect_filled(bar, 0.0, ui.visuals().extreme_bg_color);
            p.line_segment([bar.left_bottom(), bar.right_bottom()], egui::Stroke::new(1.0, env.pal.muted));
            for (side, x0) in [(0usize, ox), (1, ox + num_w + pane_w + GUTTER)] {
                let mut x = x0 + num_w;
                for (ci, c) in self.cmp.columns.iter().enumerate() {
                    let cell = Rect::from_min_size(Pos2::new(x, bar.min.y), Vec2::new(col_w[ci], row_h));
                    x += col_w[ci];
                    let present = if side == 0 { c.left } else { c.right }.is_some();
                    if !present {
                        util::hatch(&p, cell, env.pal.filler_bg, env.pal.hatch);
                    }
                    let name = c.name.clone();
                    let color = if present { env.pal.accent } else { env.pal.muted };
                    p.with_clip_rect(cell.intersect(bar)).text(Pos2::new(cell.min.x + cw * 0.5, bar.center().y), Align2::LEFT_CENTER, name, font.clone(), color);
                }
            }
        }
    }
}
