//! The Version Compare and Media Compare screen: what two files say about themselves, side by side.

use crate::version::{self, Details};
use crate::{chrome, util, Action, Cmd, Env, Info};
use eframe::egui::{self, Key, RichText, ScrollArea, TextEdit};

/// Larger files are refused rather than read into memory.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

pub struct VersionTab {
    /// Media Compare (audio and pictures) instead of Version Compare.
    pub media: bool,
    pub left_path: String,
    pub right_path: String,
    left: Details,
    right: Details,
    errors: [String; 2],
    diffs_only: bool,
    pending: Vec<Cmd>,
}

fn load(path: &str, media: bool) -> Result<Details, String> {
    if path.is_empty() {
        return Ok(Vec::new());
    }
    if media {
        return crate::media::details(std::path::Path::new(path));
    }
    let meta = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
    if meta.len() > MAX_BYTES {
        return Err(format!("Too large to read (over {})", util::human_size(MAX_BYTES)));
    }
    version::details(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?)
}

/// Every name from either side, in the order first seen, with both values.
fn rows(left: &Details, right: &Details) -> Vec<(String, Option<String>, Option<String>)> {
    let get = |d: &Details, k: &str| d.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let mut names: Vec<&String> = left.iter().map(|(k, _)| k).collect();
    for (i, (k, _)) in right.iter().enumerate() {
        if !names.contains(&k) {
            // beside its neighbour on the right, not at the end
            let at = i.checked_sub(1).and_then(|p| names.iter().position(|n| **n == right[p].0)).map_or(names.len(), |p| p + 1);
            names.insert(at, k);
        }
    }
    names.into_iter().map(|k| (k.clone(), get(left, k), get(right, k))).collect()
}

impl VersionTab {
    pub fn new(left: &str, right: &str, media: bool) -> Self {
        let mut t = Self { media, left_path: left.into(), right_path: right.into(), left: Vec::new(), right: Vec::new(), errors: Default::default(), diffs_only: false, pending: Vec::new() };
        t.reload();
        t
    }

    pub fn from_details(left: Details, right: Details, media: bool) -> Self {
        let mut t = Self::new("", "", media);
        t.left = left;
        t.right = right;
        t
    }

    pub fn title(&self) -> String {
        let n = |p: &str, d: &str| if p.is_empty() { d.to_string() } else { util::file_name(p).to_string() };
        format!("{} ↔ {} ({})", n(&self.left_path, "Left"), n(&self.right_path, "Right"), self.key())
    }

    fn key(&self) -> &'static str {
        if self.media { "media" } else { "version" }
    }

    fn reload(&mut self) {
        for (side, path) in [&self.left_path, &self.right_path].into_iter().enumerate() {
            let (details, error) = match load(path.trim(), self.media) {
                Ok(d) => (d, String::new()),
                Err(e) => (Vec::new(), e),
            };
            if side == 0 {
                self.left = details;
            } else {
                self.right = details;
            }
            self.errors[side] = error;
        }
    }

    fn differing(&self) -> usize {
        rows(&self.left, &self.right).iter().filter(|r| r.1 != r.2).count()
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let name = |p: &str| if p.is_empty() { "Not chosen".to_string() } else { p.to_string() };
        vec![("Left file", name(&self.left_path)), ("Right file", name(&self.right_path)), ("Differing details", self.differing().to_string())]
    }

    pub fn status_line(&self) -> String {
        if let Some(e) = self.errors.iter().find(|e| !e.is_empty()) {
            return e.clone();
        }
        if self.left.is_empty() && self.right.is_empty() {
            return if self.media { "Choose two audio or picture files" } else { "Choose two programs or libraries" }.into();
        }
        match self.differing() {
            0 => "The details match; use Hex Compare to check the bytes".into(),
            n => format!("{n} differing detail(s)"),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        let mut reload = false;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Reload => reload = true,
                Cmd::Swap => {
                    std::mem::swap(&mut self.left_path, &mut self.right_path);
                    std::mem::swap(&mut self.left, &mut self.right);
                    self.errors.swap(0, 1);
                }
                Cmd::DiffsOnly => self.diffs_only = !self.diffs_only,
                _ => {}
            }
        }
        ui.horizontal_wrapped(|ui| {
            chrome::session_buttons(ui, env, actions, chrome::recent_of(self.key(), &self.left_path, &self.right_path, ""));
        });
        let media = self.media;
        ui.columns(2, |cols| {
            for (side, ui) in cols.iter_mut().enumerate() {
                let path = if side == 0 { &mut self.left_path } else { &mut self.right_path };
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 90.0).max(80.0);
                    let r = ui.add(TextEdit::singleline(path).desired_width(w).hint_text(if media { "Audio or picture file" } else { "Program or library" }));
                    reload |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui.button("Browse…").clicked() {
                        let (name, types): (&str, &[&str]) = if media {
                            ("Audio and pictures", &["mp3", "flac", "m4a", "mp4", "ogg", "opus", "wav", "aac", "aiff", "wv", "ape", "png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff"])
                        } else {
                            ("Programs and libraries", &["exe", "dll", "sys", "ocx", "cpl", "efi"])
                        };
                        if let Some(p) = rfd::FileDialog::new().add_filter(name, types).add_filter("All files", &["*"]).pick_file() {
                            *path = p.to_string_lossy().into_owned();
                            reload = true;
                        }
                    }
                });
                if !self.errors[side].is_empty() {
                    ui.label(RichText::new(&self.errors[side]).size(12.0).color(env.pal.changed_band));
                }
            }
        });
        ui.horizontal(|ui| {
            ui.toggle_value(&mut self.diffs_only, "Diffs");
            reload |= ui.button("Reload").clicked();
        });
        if reload {
            self.reload();
        }
        ui.separator();
        let all = rows(&self.left, &self.right);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = ((ui.available_width() - 200.0) / 2.0 - 16.0).max(80.0);
            egui::Grid::new("version_grid").num_columns(3).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                for (name, l, r) in all.iter().filter(|x| !self.diffs_only || x.1 != x.2) {
                    let differs = l != r;
                    ui.vertical(|ui| {
                        ui.set_width(180.0);
                        ui.add(egui::Label::new(RichText::new(name).color(env.pal.muted)).truncate());
                    });
                    for v in [l, r] {
                        let mut text = RichText::new(v.as_deref().unwrap_or("—"));
                        if differs {
                            text = text.color(env.pal.changed_band);
                        }
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.add(egui::Label::new(text).wrap());
                        });
                    }
                    ui.end_row();
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_both_sides_line_up() {
        let d = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Details>();
        let got = rows(&d(&[("A", "1"), ("C", "3")]), &d(&[("A", "1"), ("B", "2"), ("C", "4")]));
        let names: Vec<&str> = got.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(names, ["A", "B", "C"]);
        assert_eq!(got[1].1, None);
    }
}
