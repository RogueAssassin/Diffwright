//! Three-way merge: a common ancestor plus two edited versions.

use crate::diff::{self, MergeChunk, Side};
use crate::util;
use crate::textedit::modified_at;
use crate::chrome;
use crate::{Action, Cmd, Env, Info};
use eframe::egui::{self, Align2, Color32, FontId, Key, Panel, Pos2, Rect, RichText, ScrollArea, Sense, TextEdit, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Left,
    Right,
    Both,
    Base,
}

pub struct MergeTab {
    pub base_path: String,
    pub left_path: String,
    pub right_path: String,
    pub out_path: String,
    base: String,
    left: String,
    right: String,
    chunks: Vec<(MergeChunk, Option<Choice>)>,
    status: String,
    /// An input was not UTF-8, so the result must not be written.
    lossy: bool,
    keep: crate::settings::Backups,
    /// The files as last read or written, to notice another program changing one before it is saved over.
    seen: Vec<(String, Option<std::time::SystemTime>)>,
    /// The output a second Save will write over although it changed.
    overwrite_armed: Option<String>,
    /// How far the three panes are scrolled to the right, in points.
    hscroll: f32,
    /// Choices made since the result was last saved.
    unsaved: bool,
    /// A second Reload will throw those choices away.
    reload_armed: bool,
}

/// The lines shown in the left, original and right panes for one chunk.
fn pane_lines(c: &MergeChunk) -> [&[String]; 3] {
    match c {
        MergeChunk::Common(l) => [l.as_slice(), l.as_slice(), l.as_slice()],
        MergeChunk::Resolved { lines, base, side } => {
            let l = if matches!(side, Side::Left | Side::Both) { lines.as_slice() } else { base.as_slice() };
            let r = if matches!(side, Side::Right | Side::Both) { lines.as_slice() } else { base.as_slice() };
            [l, base.as_slice(), r]
        }
        MergeChunk::Conflict { base, left, right } => [left.as_slice(), base.as_slice(), right.as_slice()],
    }
}

impl MergeTab {
    pub fn new(base: &str, left: &str, right: &str) -> Self {
        let mut t = Self {
            base_path: base.into(),
            left_path: left.into(),
            right_path: right.into(),
            out_path: String::new(),
            base: String::new(),
            left: String::new(),
            right: String::new(),
            chunks: vec![],
            status: String::new(),
            lossy: false,
            keep: Default::default(),
            seen: Vec::new(),
            overwrite_armed: None,
            hscroll: 0.0,
            unsaved: false,
            reload_armed: false,
        };
        t.reload();
        t
    }

    pub fn from_text(base: &str, left: &str, right: &str) -> Self {
        let mut t = Self::new("", "", "");
        t.base = base.into();
        t.left = left.into();
        t.right = right.into();
        t.recompute();
        t
    }

    pub fn title(&self) -> String {
        format!("Merge {}", util::file_name(&self.base_path))
    }

    pub fn dirty(&self) -> bool {
        self.unsaved
    }

    fn choose(&mut self, n: usize, c: Choice) {
        if self.chunks[n].1 != Some(c) {
            self.chunks[n].1 = Some(c);
            self.unsaved = true;
            self.reload_armed = false;
        }
    }

    /// Reloads, but only warns the first time when that would lose choices.
    fn request_reload(&mut self) {
        if self.unsaved && !self.reload_armed {
            self.reload_armed = true;
            self.status = "Unsaved merge choices: reload again to discard them".into();
            return;
        }
        self.reload();
    }

    /// Remembers how a file looks now.
    fn note(&mut self, path: &str) {
        self.seen.retain(|s| s.0 != path);
        self.seen.push((path.to_string(), modified_at(path)));
    }

    fn save(&mut self) {
        let path = self.out_path.clone();
        if self.lossy {
            self.status = "Not saved: an input file is not UTF-8 text".into();
            return;
        }
        let changed = self.seen.iter().any(|s| s.0 == path && s.1 != modified_at(&path));
        if changed && self.overwrite_armed.as_ref() != Some(&path) {
            self.status = "The output file changed on disk since it was opened: save again to overwrite it".into();
            self.overwrite_armed = Some(path);
            return;
        }
        if let Err(e) = crate::backup::before(std::path::Path::new(&path), self.keep.saves, &self.keep.dir) {
            self.status = format!("Not saved: {e}");
            return;
        }
        match std::fs::write(&path, self.output()) {
            Ok(()) => {
                self.status = "Saved merged result".into();
                self.overwrite_armed = None;
                self.unsaved = false;
                self.reload_armed = false;
                self.note(&path);
            }
            Err(e) => self.status = format!("Could not save: {e}"),
        }
    }

    fn reload(&mut self) {
        self.status.clear();
        self.lossy = false;
        self.overwrite_armed = None;
        self.seen = [&self.base_path, &self.left_path, &self.right_path, &self.out_path].into_iter().filter(|p| !p.is_empty()).map(|p| (p.clone(), modified_at(p))).collect();
        for (path, slot) in [
            (&self.base_path, &mut self.base),
            (&self.left_path, &mut self.left),
            (&self.right_path, &mut self.right),
        ] {
            if path.is_empty() {
                continue;
            }
            match util::read_text_file(path) {
                Ok(f) => {
                    self.lossy |= f.lossy;
                    *slot = f.text;
                }
                Err(e) => self.status = e,
            }
        }
        self.recompute();
    }

    fn recompute(&mut self) {
        let b = diff::split_lines(&self.base);
        let l = diff::split_lines(&self.left);
        let r = diff::split_lines(&self.right);
        self.chunks = diff::merge3(&b, &l, &r).into_iter().map(|c| (c, None)).collect();
        self.unsaved = false;
        self.reload_armed = false;
    }

    fn conflicts(&self) -> (usize, usize) {
        let total = self.chunks.iter().filter(|(c, _)| matches!(c, MergeChunk::Conflict { .. })).count();
        let open = self
            .chunks
            .iter()
            .filter(|(c, ch)| matches!(c, MergeChunk::Conflict { .. }) && ch.is_none())
            .count();
        (total, open)
    }

    fn output(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for (c, choice) in &self.chunks {
            match c {
                MergeChunk::Common(l) | MergeChunk::Resolved { lines: l, .. } => out.extend(l.iter().cloned()),
                MergeChunk::Conflict { base, left, right } => match choice {
                    Some(Choice::Left) => out.extend(left.iter().cloned()),
                    Some(Choice::Right) => out.extend(right.iter().cloned()),
                    Some(Choice::Both) => {
                        out.extend(left.iter().cloned());
                        out.extend(right.iter().cloned());
                    }
                    Some(Choice::Base) => out.extend(base.iter().cloned()),
                    None => {
                        out.push("<<<<<<< left".into());
                        out.extend(left.iter().cloned());
                        out.push("=======".into());
                        out.extend(right.iter().cloned());
                        out.push(">>>>>>> right".into());
                    }
                },
            }
        }
        let mut s = out.join("\n");
        if !out.is_empty() {
            s.push('\n');
        }
        s
    }

    pub fn command(&mut self, cmd: Cmd) {
        if matches!(cmd, Cmd::Reload) {
            self.request_reload();
        }
    }

    pub fn info(&self) -> Info {
        let name = |p: &str| if p.is_empty() { "Not chosen".to_string() } else { p.to_string() };
        let (total, open) = self.conflicts();
        vec![
            ("Original", name(&self.base_path)),
            ("Left (mine)", name(&self.left_path)),
            ("Right (theirs)", name(&self.right_path)),
            ("Conflicts", format!("{total}, {open} still to choose")),
        ]
    }

    pub fn status_line(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        match self.conflicts() {
            (0, _) => "No conflicts: the changes combine cleanly".into(),
            (total, open) => format!("{open} of {total} conflicts still need a choice"),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        self.keep = env.backups.clone();
        let mut reload = false;
        let mut take_all: Option<Choice> = None;
        let mut save = false;
        Panel::top(ui.scope_id().with("mrg_top")).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                chrome::session_buttons(ui, env, actions, chrome::recent_of("merge", &self.left_path, &self.right_path, &self.base_path));
            });
            for (label, which) in [("Base (ancestor)", 0), ("Left (mine)", 1), ("Right (theirs)", 2)] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(env.pal.muted));
                    let path = match which {
                        0 => &mut self.base_path,
                        1 => &mut self.left_path,
                        _ => &mut self.right_path,
                    };
                    let w = (ui.available_width() - 90.0).max(60.0);
                    let resp = ui.add(TextEdit::singleline(path).desired_width(w));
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
            ui.horizontal_wrapped(|ui| {
                if ui.button("Take all left").clicked() {
                    take_all = Some(Choice::Left);
                }
                if ui.button("Take all right").clicked() {
                    take_all = Some(Choice::Right);
                }
                if ui.button("Reload").clicked() {
                    reload = true;
                }
            });
            ui.add_space(2.0);
        });
        let (total, open) = self.conflicts();
        Panel::bottom(ui.scope_id().with("mrg_bot")).show(ui, |ui| {
            ui.horizontal(|ui| {
                if total == 0 {
                    ui.colored_label(env.pal.accent, "No conflicts — the changes combine cleanly");
                } else {
                    ui.label(format!("{open} of {total} conflicts still need a choice"));
                }
                ui.separator();
                ui.label("Save merged result to:");
                ui.add(TextEdit::singleline(&mut self.out_path).desired_width(260.0));
                if ui.button("Browse…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().save_file() {
                        self.out_path = p.to_string_lossy().into_owned();
                        // the dialog has already asked about replacing it
                        let chosen = self.out_path.clone();
                        self.note(&chosen);
                    }
                }
                if ui.add_enabled(!self.out_path.is_empty(), egui::Button::new("Save")).clicked() {
                    save = true;
                }
                if !self.status.is_empty() {
                    ui.separator();
                    ui.label(&self.status);
                }
            });
        });
        let out_text = self.output();
        Panel::bottom(ui.scope_id().with("mrg_out")).resizable(true).default_size(190.0).show(ui, |ui| {
            ui.label(RichText::new("Merged result").strong());
            let mut view = out_text.clone();
            ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                ui.add(TextEdit::multiline(&mut view).code_editor().desired_width(f32::INFINITY).interactive(true));
            });
        });
        let mut set_choice: Option<(usize, Choice)> = None;
        egui::CentralPanel::default().show(ui, |ui| {
            let font = FontId::monospace(env.font);
            let cw = ui.painter().layout_no_wrap("M".into(), font.clone(), Color32::WHITE).size().x;
            let row_h = (env.font * 1.45).ceil();
            let pal = &env.pal;
            let gutter_w = 16.0;
            let total_w = ui.available_width();
            let pane_w = ((total_w - 2.0 * gutter_w) / 3.0).floor().max(100.0);
            let num_w = if env.line_numbers { cw * 4.0 + 14.0 } else { 8.0 };

            // one display row per line, plus a header row above each conflict
            let mut rows: Vec<(usize, Option<usize>)> = Vec::new();
            let mut starts: Vec<[usize; 3]> = Vec::with_capacity(self.chunks.len());
            let mut acc = [0usize; 3];
            let mut longest = 0usize;
            for (n, (c, _)) in self.chunks.iter().enumerate() {
                starts.push(acc);
                let cols = pane_lines(c);
                for k in 0..3 {
                    acc[k] += cols[k].len();
                    longest = longest.max(cols[k].iter().map(|s| s.len()).max().unwrap_or(0));
                }
                if matches!(c, MergeChunk::Conflict { .. }) {
                    rows.push((n, None));
                }
                for i in 0..cols.iter().map(|s| s.len()).max().unwrap_or(0) {
                    rows.push((n, Some(i)));
                }
            }
            let max_scroll = (longest as f32 * cw + 24.0 - (pane_w - num_w)).max(0.0);
            self.hscroll = self.hscroll.clamp(0.0, max_scroll);
            if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
                let (d, shift) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers.shift));
                let dx = if d.x != 0.0 { d.x } else if shift { d.y } else { 0.0 };
                self.hscroll = (self.hscroll - dx).clamp(0.0, max_scroll);
            }
            let hscroll = self.hscroll;

            let (hrect, _) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::hover());
            for (k, label) in ["Left (mine)", "Original", "Right (theirs)"].into_iter().enumerate() {
                ui.painter().text(
                    Pos2::new(hrect.min.x + k as f32 * (pane_w + gutter_w) + 8.0, hrect.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(env.font * 0.9),
                    pal.muted,
                );
            }
            ui.separator();

            let mut area = ScrollArea::vertical().auto_shrink(false);
            if max_scroll > 0.0 {
                area = area.max_height((ui.available_height() - 24.0).max(60.0));
            }
            let chunks = &self.chunks;
            area.show_rows(ui, row_h, rows.len(), |ui, range| {
                for vi in range {
                    let (n, line) = rows[vi];
                    let (chunk, choice) = &chunks[n];
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::hover());
                    let band = match chunk {
                        MergeChunk::Common(_) => None,
                        MergeChunk::Resolved { side: Side::Left, .. } => Some(pal.left_band),
                        MergeChunk::Resolved { side: Side::Right, .. } => Some(pal.right_band),
                        MergeChunk::Resolved { side: Side::Both, .. } => Some(pal.muted),
                        MergeChunk::Conflict { .. } => Some(if choice.is_some() { pal.accent } else { pal.changed_band }),
                    };
                    let Some(i) = line else {
                        // header of a conflict: the choices
                        let p = ui.painter();
                        p.rect_filled(rect, 0.0, pal.changed_band.gamma_multiply(0.28));
                        p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(3.0, row_h)), 0.0, pal.changed_band);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 0.0))), |ui| {
                            ui.spacing_mut().interact_size.y = row_h;
                            ui.horizontal_centered(|ui| {
                                ui.label(RichText::new(format!("Conflict {}", n + 1)).strong().size(env.font * 0.9));
                                for (c, label) in [(Choice::Left, "Use left"), (Choice::Right, "Use right"), (Choice::Both, "Both"), (Choice::Base, "Original")] {
                                    if ui.selectable_label(*choice == Some(c), RichText::new(label).size(env.font * 0.85)).clicked() {
                                        set_choice = Some((n, c));
                                    }
                                }
                            });
                        });
                        continue;
                    };
                    let cols = pane_lines(chunk);
                    let chosen: &[usize] = match choice {
                        Some(Choice::Left) => &[0],
                        Some(Choice::Right) => &[2],
                        Some(Choice::Both) => &[0, 2],
                        Some(Choice::Base) => &[1],
                        None => &[],
                    };
                    let p = ui.painter();
                    let tc = ui.visuals().text_color();
                    for k in 0..3 {
                        let cr = Rect::from_min_size(Pos2::new(rect.min.x + k as f32 * (pane_w + gutter_w), rect.min.y), Vec2::new(pane_w, row_h));
                        let present = i < cols[k].len();
                        let tint = match chunk {
                            MergeChunk::Common(_) => None,
                            MergeChunk::Resolved { side, .. } => match (side, k) {
                                (Side::Left, 0) => Some(pal.left_only_bg),
                                (Side::Right, 2) => Some(pal.right_only_bg),
                                (Side::Both, 0) | (Side::Both, 2) => Some(pal.filler_bg),
                                _ => None,
                            },
                            MergeChunk::Conflict { .. } => Some(if chosen.contains(&k) { pal.accent.gamma_multiply(0.22) } else { pal.changed_bg }),
                        };
                        if !present && !matches!(chunk, MergeChunk::Common(_)) {
                            util::hatch(p, cr, pal.filler_bg, pal.hatch);
                        } else if let Some(c) = tint {
                            p.rect_filled(cr, 0.0, c);
                        }
                        if let (Some(b), true) = (band, present) {
                            let marked = match chunk {
                                MergeChunk::Conflict { .. } => true,
                                MergeChunk::Resolved { side, .. } => matches!((side, k), (Side::Left, 0) | (Side::Right, 2) | (Side::Both, 0) | (Side::Both, 2)),
                                MergeChunk::Common(_) => false,
                            };
                            if marked {
                                let m = if matches!(chunk, MergeChunk::Conflict { .. }) && !chosen.contains(&k) { pal.changed_band } else { b };
                                p.rect_filled(Rect::from_min_size(cr.min, Vec2::new(3.0, row_h)), 0.0, m);
                            }
                        }
                        let Some(s) = cols[k].get(i) else { continue };
                        if env.line_numbers {
                            p.text(Pos2::new(cr.min.x + num_w - 8.0, cr.center().y), Align2::RIGHT_CENTER, (starts[n][k] + i + 1).to_string(), FontId::monospace(env.font * 0.85), pal.gutter);
                        }
                        let clip = Rect::from_min_max(Pos2::new(cr.min.x + num_w, cr.min.y), cr.max);
                        let g = p.layout_no_wrap(s.replace('\t', &" ".repeat(crate::formats::tab_width(&self.left_path))), font.clone(), tc);
                        p.with_clip_rect(clip).galley(Pos2::new(clip.min.x - hscroll, cr.min.y + (row_h - env.font * 1.2) / 2.0), g, tc);
                    }
                    // the bands between the panes join each change to its neighbours
                    if let Some(b) = band {
                        for k in 0..2 {
                            let g = Rect::from_min_size(Pos2::new(rect.min.x + pane_w + k as f32 * (pane_w + gutter_w), rect.min.y), Vec2::new(gutter_w, row_h));
                            p.rect_filled(g, 0.0, b.gamma_multiply(0.22));
                            p.rect_filled(Rect::from_min_size(g.min, Vec2::new(2.0, row_h)), 0.0, b);
                            p.rect_filled(Rect::from_min_size(Pos2::new(g.right() - 2.0, g.top()), Vec2::new(2.0, row_h)), 0.0, b);
                        }
                    }
                }
            });
            if max_scroll > 0.0 {
                ui.spacing_mut().slider_width = (total_w - 24.0).max(80.0);
                ui.add(egui::Slider::new(&mut self.hscroll, 0.0..=max_scroll).show_value(false));
            }
        });
        if let Some((n, c)) = set_choice {
            self.choose(n, c);
        }        if let Some(c) = take_all {
            for n in 0..self.chunks.len() {
                if matches!(self.chunks[n].0, MergeChunk::Conflict { .. }) {
                    self.choose(n, c);
                }
            }
        }
        if save {
            self.save();
        }
        if reload {
            self.request_reload();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_unsaved_work_until_saved() {
        let dir = std::env::temp_dir().join(format!("dw-merge-dirty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut t = MergeTab::from_text("a\n", "b\n", "c\n");
        assert!(!t.dirty());
        t.choose(0, Choice::Left);
        assert!(t.dirty());
        t.command(Cmd::Reload);
        assert!(t.dirty() && t.chunks[0].1.is_some(), "the first reload only warns");
        t.out_path = dir.join("out.txt").display().to_string();
        t.save();
        assert!(!t.dirty());
        t.choose(0, Choice::Right);
        t.command(Cmd::Reload);
        t.command(Cmd::Reload);
        assert!(!t.dirty() && t.chunks[0].1.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn asks_before_writing_over_a_file_changed_elsewhere() {
        let dir = std::env::temp_dir().join(format!("diffwright-merge-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mine.txt").to_string_lossy().into_owned();
        std::fs::write(&file, "one\n").unwrap();
        let mut t = MergeTab::new(&file, &file, &file);
        t.out_path = file.clone();
        // as if another program had written it since it was read
        t.seen.iter_mut().for_each(|s| s.1 = None);
        std::fs::write(&file, "theirs\n").unwrap();
        t.save();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs\n");
        t.save();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "one\n");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
