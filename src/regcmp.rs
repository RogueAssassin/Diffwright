//! The Registry Compare screen: two `.reg` files or live keys, value by value.

use crate::registry::{self, Row};
use crate::{chrome, util, Action, Cmd, Env, Info};
use eframe::egui::{self, Key, RichText, ScrollArea, TextEdit};
use std::sync::mpsc::{channel, Receiver};

/// Long data is cut on screen; the comparison always uses all of it.
const SHOWN: usize = 400;

struct Loaded {
    rows: Vec<Row>,
    errors: [String; 2],
}

pub struct RegistryTab {
    pub left: String,
    pub right: String,
    rows: Vec<Row>,
    errors: [String; 2],
    diffs_only: bool,
    rx: Option<Receiver<Loaded>>,
    pending: Vec<Cmd>,
}

fn read(left: &str, right: &str) -> Loaded {
    let keys = [registry::full_key(left), registry::full_key(right)];
    let mut errors: [String; 2] = Default::default();
    let mut sides = [left, right].into_iter().enumerate().map(|(i, source)| {
        if source.is_empty() {
            return Default::default();
        }
        let reg = registry::load(source).unwrap_or_else(|e| {
            errors[i] = e;
            Default::default()
        });
        // two live keys are compared by what is under them, wherever they are
        match &keys {
            [Some(a), Some(b)] => registry::relative_to(reg, if i == 0 { a } else { b }),
            _ => reg,
        }
    });
    let (l, r) = (sides.next().unwrap_or_default(), sides.next().unwrap_or_default());
    drop(sides);
    Loaded { rows: registry::compare(&l, &r), errors }
}

fn short(value: &str) -> String {
    let line = value.replace('\n', "⏎");
    match line.char_indices().nth(SHOWN) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

impl RegistryTab {
    pub fn new(left: &str, right: &str) -> Self {
        let mut t = Self { left: left.into(), right: right.into(), rows: Vec::new(), errors: Default::default(), diffs_only: false, rx: None, pending: Vec::new() };
        t.reload();
        t
    }

    pub fn from_text(left: &str, right: &str) -> Self {
        let mut t = Self::new("", "");
        t.rows = registry::compare(&registry::parse(left).unwrap_or_default(), &registry::parse(right).unwrap_or_default());
        t
    }

    pub fn title(&self) -> String {
        let n = |p: &str, d: &str| if p.is_empty() { d.to_string() } else { util::file_name(p).to_string() };
        format!("{} ↔ {} (registry)", n(&self.left, "Left"), n(&self.right, "Right"))
    }

    fn reload(&mut self) {
        self.rows.clear();
        self.errors = Default::default();
        self.rx = None;
        let (left, right) = (self.left.trim().to_string(), self.right.trim().to_string());
        if left.is_empty() && right.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(read(&left, &right));
        });
    }

    fn differing(&self) -> usize {
        // a key found on one side only counts once, as do its values
        self.rows.iter().filter(|r| r.differs && (r.name.is_some() || r.left.is_none() || r.right.is_none())).count()
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let name = |p: &str| if p.is_empty() { "Not chosen".to_string() } else { p.to_string() };
        vec![("Left", name(&self.left)), ("Right", name(&self.right)), ("Differences", self.differing().to_string())]
    }

    pub fn status_line(&self) -> String {
        if self.rx.is_some() {
            return "Reading…".into();
        }
        if let Some(e) = self.errors.iter().find(|e| !e.is_empty()) {
            return e.clone();
        }
        if self.rows.is_empty() {
            return "Choose two .reg files or type two registry keys".into();
        }
        match self.differing() {
            0 => "No differences".into(),
            n => format!("{n} difference(s)"),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(done) => {
                    self.rows = done.rows;
                    self.errors = done.errors;
                    self.rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.rx = None,
            }
        }
        let mut reload = false;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Reload => reload = true,
                Cmd::Swap => {
                    std::mem::swap(&mut self.left, &mut self.right);
                    reload = true;
                }
                Cmd::DiffsOnly => self.diffs_only = !self.diffs_only,
                _ => {}
            }
        }
        ui.horizontal_wrapped(|ui| {
            chrome::session_buttons(ui, env, actions, chrome::recent_of("registry", &self.left, &self.right, ""));
        });
        ui.columns(2, |cols| {
            for (side, ui) in cols.iter_mut().enumerate() {
                let path = if side == 0 { &mut self.left } else { &mut self.right };
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 90.0).max(80.0);
                    let hint = if cfg!(windows) { r".reg file, or a key such as HKCU\Software" } else { ".reg file" };
                    let r = ui.add(TextEdit::singleline(path).desired_width(w).hint_text(hint));
                    reload |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui.button("Browse…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Registry exports", &["reg"]).add_filter("All files", &["*"]).pick_file() {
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
        let shown: Vec<&Row> = self.rows.iter().filter(|r| !self.diffs_only || r.differs).collect();
        let row_h = ui.spacing().interact_size.y;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_h, shown.len(), |ui, range| {
            let width = ((ui.available_width() - 220.0) / 2.0 - 16.0).max(80.0);
            for row in &shown[range] {
                ui.horizontal(|ui| {
                    let cell = |ui: &mut egui::Ui, w: f32, text: RichText, hover: &str| {
                        ui.allocate_ui_with_layout(egui::vec2(w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(w);
                            let r = ui.add(egui::Label::new(text).truncate());
                            if !hover.is_empty() {
                                r.on_hover_text(hover);
                            }
                        });
                    };
                    let Some(name) = &row.name else {
                        let mut text = RichText::new(&row.key).strong();
                        let only = match (&row.left, &row.right) {
                            (Some(_), None) => "  (left only)",
                            (None, Some(_)) => "  (right only)",
                            _ => "",
                        };
                        if !only.is_empty() {
                            text = text.color(env.pal.changed_band);
                        }
                        cell(ui, ui.available_width(), text, "");
                        ui.label(RichText::new(only).color(env.pal.muted));
                        return;
                    };
                    let name = if name.is_empty() { "(Default)" } else { name };
                    cell(ui, 220.0, RichText::new(format!("    {name}")).color(env.pal.muted), name);
                    for value in [&row.left, &row.right] {
                        let full = value.as_deref().unwrap_or("—");
                        let text = short(full);
                        let mut rich = RichText::new(&text);
                        if row.differs {
                            rich = rich.color(env.pal.changed_band);
                        }
                        cell(ui, width, rich, &text);
                    }
                });
            }
        });
    }
}
