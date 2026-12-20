//! Three-way merge: a common ancestor plus two edited versions.

use crate::diff::{self, MergeChunk, Side};
use crate::util;
use crate::{Cmd, Env, Info};
use eframe::egui::{self, Color32, FontId, Key, Panel, RichText, ScrollArea, TextEdit};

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

    fn reload(&mut self) {
        self.status.clear();
        self.lossy = false;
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
                MergeChunk::Common(l) | MergeChunk::Resolved(l, _) => out.extend(l.iter().cloned()),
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
            self.reload();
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

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env) {
        let mut reload = false;
        let mut take_all: Option<Choice> = None;
        let mut save = false;
        Panel::top(ui.scope_id().with("mrg_top")).show(ui, |ui| {
            ui.add_space(4.0);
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
        Panel::right(ui.scope_id().with("mrg_out")).default_size(380.0).show(ui, |ui| {
            ui.label(RichText::new("Merged result").strong());
            let mut view = out_text.clone();
            ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                ui.add(TextEdit::multiline(&mut view).code_editor().desired_width(f32::INFINITY).interactive(true));
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let mono = FontId::monospace(env.font);
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (n, (chunk, choice)) in self.chunks.iter_mut().enumerate() {
                    match chunk {
                        MergeChunk::Common(lines) => {
                            if lines.len() > 6 {
                                egui::CollapsingHeader::new(format!("⋯ {} unchanged lines", lines.len()))
                                    .id_salt(("common", n))
                                    .show(ui, |ui| {
                                        for l in lines.iter() {
                                            ui.label(RichText::new(l).font(mono.clone()));
                                        }
                                    });
                            } else {
                                for l in lines.iter() {
                                    ui.label(RichText::new(l).font(mono.clone()));
                                }
                            }
                        }
                        MergeChunk::Resolved(lines, side) => {
                            let (bg, tag) = match side {
                                Side::Left => (env.pal.left_only_bg, "changed on left"),
                                Side::Right => (env.pal.right_only_bg, "changed on right"),
                                Side::Both => (env.pal.filler_bg, "same change on both"),
                            };
                            egui::Frame::new().fill(bg).inner_margin(4.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(tag).small().color(env.pal.muted));
                                if lines.is_empty() {
                                    ui.label(RichText::new("(lines removed)").italics().color(env.pal.muted));
                                }
                                for l in lines.iter() {
                                    ui.label(RichText::new(l).font(mono.clone()));
                                }
                            });
                        }
                        MergeChunk::Conflict { base, left, right } => {
                            egui::Frame::new()
                                .fill(env.pal.changed_bg)
                                .stroke(egui::Stroke::new(1.0, env.pal.changed_strong))
                                .inner_margin(6.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!("Conflict {}", n + 1)).strong());
                                        for (c, label) in [
                                            (Choice::Left, "Use left"),
                                            (Choice::Right, "Use right"),
                                            (Choice::Both, "Both"),
                                            (Choice::Base, "Original"),
                                        ] {
                                            if ui.selectable_label(*choice == Some(c), label).clicked() {
                                                *choice = Some(c);
                                            }
                                        }
                                    });
                                    ui.columns(3, |cols| {
                                        for (i, (title, lines)) in
                                            [("Left", &*left), ("Original", &*base), ("Right", &*right)].into_iter().enumerate()
                                        {
                                            cols[i].label(RichText::new(title).small().color(env.pal.muted));
                                            if lines.is_empty() {
                                                cols[i].label(RichText::new("(nothing)").italics().color(env.pal.muted));
                                            }
                                            for l in lines {
                                                cols[i].label(RichText::new(l).font(mono.clone()).color(Color32::PLACEHOLDER));
                                            }
                                        }
                                    });
                                });
                        }
                    }
                }
            });
        });
        if let Some(c) = take_all {
            for (ch, sel) in self.chunks.iter_mut() {
                if matches!(ch, MergeChunk::Conflict { .. }) {
                    *sel = Some(c);
                }
            }
        }
        if save && self.lossy {
            self.status = "Not saved: an input file is not UTF-8 text".into();
        } else if save {
            match std::fs::write(&self.out_path, self.output()) {
                Ok(()) => self.status = "Saved merged result".into(),
                Err(e) => self.status = format!("Could not save: {e}"),
            }
        }
        if reload {
            self.reload();
        }
    }
}
