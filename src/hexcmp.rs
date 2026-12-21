//! Byte-by-byte comparison of two files.

use crate::util;
use crate::chrome;
use crate::{Action, Cmd, Env, Info};
use eframe::egui::{self, Align2, FontId, Key, Panel, Pos2, Rect, ScrollArea, Sense, TextEdit, Vec2};

const PER_ROW: usize = 16;
const MAX_BYTES: u64 = 256 * 1024 * 1024;

pub struct HexTab {
    pub left_path: String,
    pub right_path: String,
    lb: Vec<u8>,
    rb: Vec<u8>,
    diff_rows: Vec<usize>,
    diff_bytes: usize,
    cur: usize,
    scroll_to: Option<usize>,
    status: String,
    pending: Vec<Cmd>,
}

fn load(path: &str) -> Result<Vec<u8>, String> {
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let len = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?.len();
    if len > MAX_BYTES {
        return Err(format!("{path}: larger than {} MB", MAX_BYTES / 1024 / 1024));
    }
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

impl HexTab {
    pub fn new(left: &str, right: &str) -> Self {
        let mut t = Self {
            left_path: left.into(),
            right_path: right.into(),
            lb: vec![],
            rb: vec![],
            diff_rows: vec![],
            diff_bytes: 0,
            cur: 0,
            scroll_to: None,
            status: String::new(),
            pending: Vec::new(),
        };
        t.reload();
        t
    }

    pub fn from_bytes(l: Vec<u8>, r: Vec<u8>) -> Self {
        let mut t = Self::new("", "");
        t.lb = l;
        t.rb = r;
        t.recompute();
        t
    }

    pub fn title(&self) -> String {
        let n = |p: &str, d: &str| if p.is_empty() { d.to_string() } else { util::file_name(p) };
        format!("{} ↔ {} (hex)", n(&self.left_path, "Left"), n(&self.right_path, "Right"))
    }

    fn reload(&mut self) {
        self.status.clear();
        match load(&self.left_path) {
            Ok(b) => self.lb = b,
            Err(e) => self.status = e,
        }
        match load(&self.right_path) {
            Ok(b) => self.rb = b,
            Err(e) => self.status = e,
        }
        self.recompute();
    }

    fn recompute(&mut self) {
        let n = self.lb.len().max(self.rb.len());
        self.diff_rows.clear();
        self.diff_bytes = 0;
        let mut last_row = usize::MAX;
        for i in 0..n {
            if self.lb.get(i) != self.rb.get(i) {
                self.diff_bytes += 1;
                let row = i / PER_ROW;
                if row != last_row {
                    self.diff_rows.push(row);
                    last_row = row;
                }
            }
        }
        self.cur = 0;
        if let Some(&r) = self.diff_rows.first() {
            self.scroll_to = Some(r);
        }
    }

    fn goto(&mut self, i: usize) {
        if self.diff_rows.is_empty() {
            return;
        }
        self.cur = i.min(self.diff_rows.len() - 1);
        self.scroll_to = Some(self.diff_rows[self.cur]);
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let name = |p: &str| if p.is_empty() { "Not chosen".to_string() } else { p.to_string() };
        vec![
            ("Left file", name(&self.left_path)),
            ("Right file", name(&self.right_path)),
            ("Sizes", format!("{} left, {} right", util::human_size(self.lb.len() as u64), util::human_size(self.rb.len() as u64))),
            ("Differing bytes", self.diff_bytes.to_string()),
            ("Differing rows", self.diff_rows.len().to_string()),
        ]
    }

    pub fn status_line(&self) -> String {
        let mut s = match self.diff_bytes {
            0 => "No differing bytes".to_string(),
            n => format!("{n} differing bytes, row {} of {}", self.cur + 1, self.diff_rows.len()),
        };
        if !self.status.is_empty() {
            s.push_str("   ·   ");
            s.push_str(&self.status);
        }
        s
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        let mut reload = false;
        let mut go: Option<isize> = None;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Next => go = Some(1),
                Cmd::Prev => go = Some(-1),
                Cmd::Reload => reload = true,
                Cmd::Swap => {
                    std::mem::swap(&mut self.left_path, &mut self.right_path);
                    std::mem::swap(&mut self.lb, &mut self.rb);
                    self.recompute();
                }
                _ => {}
            }
        }
        Panel::top(ui.scope_id().with("hex_top")).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                chrome::session_buttons(ui, env, actions, chrome::recent_of("hex", &self.left_path, &self.right_path, ""));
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
                            if let Some(p) = rfd::FileDialog::new().pick_file() {
                                *path = p.to_string_lossy().into_owned();
                                reload = true;
                            }
                        }
                    });
                }
            });
            ui.horizontal(|ui| {
                if ui.button("◀ Prev").clicked() {
                    go = Some(-1);
                }
                if ui.button("Next ▶").clicked() {
                    go = Some(1);
                }
                if ui.button("Reload").clicked() {
                    reload = true;
                }
            });
            ui.add_space(2.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let font = FontId::monospace(env.font);
            let cw = ui.painter().layout_no_wrap("M".into(), font.clone(), egui::Color32::WHITE).size().x;
            let row_h = (env.font * 1.4).ceil();
            let rows = self.lb.len().max(self.rb.len()).div_ceil(PER_ROW);
            let off_w = cw * 10.0;
            let hex_w = cw * (PER_ROW as f32 * 3.0 + 1.0);
            let asc_w = cw * (PER_ROW as f32 + 2.0);
            let pane_w = hex_w + asc_w;
            let gutter = 22.0;
            let total = off_w + pane_w * 2.0 + gutter + 10.0;
            let mut area = ScrollArea::both().auto_shrink(false);
            if let Some(r) = self.scroll_to.take() {
                area = area.vertical_scroll_offset((r as f32 * row_h - row_h * 3.0).max(0.0));
            }
            let cur_row = self.diff_rows.get(self.cur).copied();
            area.show_rows(ui, row_h, rows, |ui, range| {
                ui.set_min_width(total);
                for row in range {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, row_h), Sense::hover());
                    let p = ui.painter();
                    let tc = ui.visuals().text_color();
                    // a row with differences: tinted in both panes, joined by a band in the gutter
                    if self.diff_rows.binary_search(&row).is_ok() {
                        for side in 0..2 {
                            let x0 = rect.min.x + off_w + side as f32 * (pane_w + gutter);
                            p.rect_filled(Rect::from_min_size(Pos2::new(x0, rect.min.y), Vec2::new(pane_w, row_h)), 0.0, env.pal.changed_bg);
                        }
                        let g = Rect::from_min_size(Pos2::new(rect.min.x + off_w + pane_w, rect.min.y), Vec2::new(gutter, row_h));
                        p.rect_filled(g, 0.0, env.pal.changed_band.gamma_multiply(if cur_row == Some(row) { 0.42 } else { 0.22 }));
                        p.rect_filled(Rect::from_min_size(g.min, Vec2::new(3.0, row_h)), 0.0, env.pal.changed_band);
                        p.rect_filled(Rect::from_min_size(Pos2::new(g.right() - 3.0, g.top()), Vec2::new(3.0, row_h)), 0.0, env.pal.changed_band);
                    }
                    if cur_row == Some(row) {
                        let s = egui::Stroke::new(1.5, env.pal.current_outline);
                        p.line_segment([rect.left_top(), rect.right_top()], s);
                        p.line_segment([rect.left_bottom(), rect.right_bottom()], s);
                    }                    p.text(
                        Pos2::new(rect.min.x + 6.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("{:08X}", row * PER_ROW),
                        font.clone(),
                        env.pal.gutter,
                    );
                    for (side, data) in [(0usize, &self.lb), (1, &self.rb)] {
                        let other = if side == 0 { &self.rb } else { &self.lb };
                        let x0 = rect.min.x + off_w + side as f32 * (pane_w + gutter);
                        for k in 0..PER_ROW {
                            let i = row * PER_ROW + k;
                            let mine = data.get(i);
                            let diff = mine != other.get(i);
                            if mine.is_none() && other.get(i).is_none() {
                                continue;
                            }
                            let hx = x0 + k as f32 * cw * 3.0;
                            let ax = x0 + hex_w + k as f32 * cw;
                            if diff {
                                p.rect_filled(
                                    Rect::from_min_size(Pos2::new(hx - cw * 0.25, rect.min.y), Vec2::new(cw * 2.5, row_h)),
                                    2.0,
                                    env.pal.changed_strong,
                                );
                                p.rect_filled(
                                    Rect::from_min_size(Pos2::new(ax, rect.min.y), Vec2::new(cw, row_h)),
                                    0.0,
                                    env.pal.changed_strong,
                                );
                            }
                            if mine.is_none() {
                                // the other file is longer here: stripes where this one has no byte
                                util::hatch(p, Rect::from_min_size(Pos2::new(hx - cw * 0.25, rect.min.y), Vec2::new(cw * 2.5, row_h)), env.pal.filler_bg, env.pal.hatch);
                                util::hatch(p, Rect::from_min_size(Pos2::new(ax, rect.min.y), Vec2::new(cw, row_h)), env.pal.filler_bg, env.pal.hatch);
                            }
                            if let Some(&b) = mine {
                                p.text(Pos2::new(hx, rect.center().y), Align2::LEFT_CENTER, format!("{b:02X}"), font.clone(), tc);
                                let ch = if (0x20..0x7f).contains(&b) { b as char } else { '.' };
                                p.text(Pos2::new(ax, rect.center().y), Align2::LEFT_CENTER, ch.to_string(), font.clone(), tc);
                            }
                        }
                    }
                }
            });
        });
        if reload {
            self.reload();
        }
        match go {
            Some(1) if self.cur + 1 < self.diff_rows.len() => self.goto(self.cur + 1),
            Some(-1) if self.cur > 0 => self.goto(self.cur - 1),
            _ => {}
        }
    }
}
