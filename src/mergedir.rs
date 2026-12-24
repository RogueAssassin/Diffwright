//! The Folder Merge screen: pick the original, the two changed folders and an empty output folder, settle the
//! conflicts, then write the result.

use crate::foldermerge::{self as fm, Choice, From, Item, Report, State};
use crate::{chrome, util, Action, Cmd, Env, Info, Recent};
use eframe::egui::{self, Align2, Key, RichText, ScrollArea, TextEdit, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

enum Done {
    Planned(Result<Vec<Item>, String>),
    Ran(Result<Report, String>),
}

pub struct MergeDirTab {
    pub base: String,
    pub left: String,
    pub right: String,
    output: String,
    /// The folders of the last preview; a merge reads these, not a half-typed path.
    roots: Option<[PathBuf; 3]>,
    items: Vec<Item>,
    /// Show the files that need no attention too.
    show_all: bool,
    rx: Option<Receiver<Done>>,
    writing: bool,
    confirm: bool,
    status: String,
    problems: Vec<String>,
    pending: Vec<Cmd>,
}

fn state_name(s: State) -> &'static str {
    match s {
        State::Unchanged => "Unchanged",
        State::FromLeft => "Left changed",
        State::FromRight => "Right changed",
        State::Same => "Both, the same",
        State::Deleted => "Deleted",
        State::AutoMerged => "Merged",
        State::Conflict => "Conflict",
        State::Clash => "File and folder",
    }
}

impl MergeDirTab {
    pub fn new(base: &str, left: &str, right: &str) -> Self {
        let mut t = Self {
            base: base.into(),
            left: left.into(),
            right: right.into(),
            output: String::new(),
            roots: None,
            items: Vec::new(),
            show_all: false,
            rx: None,
            writing: false,
            confirm: false,
            status: String::new(),
            problems: Vec::new(),
            pending: Vec::new(),
        };
        t.preview();
        t
    }

    pub fn title(&self) -> String {
        format!("Merge {} + {}", util::file_name(&self.left), util::file_name(&self.right))
    }

    /// Files are being written, so closing should ask first.
    pub fn busy(&self) -> bool {
        self.writing
    }

    fn preview(&mut self) {
        if self.writing {
            return;
        }
        self.items.clear();
        self.roots = None;
        self.rx = None;
        self.confirm = false;
        let paths = [&self.base, &self.left, &self.right].map(|p| p.trim().to_string());
        if paths.iter().any(String::is_empty) {
            self.status = "Choose the original folder and the two changed ones".into();
            return;
        }
        let roots = paths.map(PathBuf::from);
        self.roots = Some(roots.clone());
        self.status = "Reading the folders…".into();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Done::Planned(fm::plan(&roots)));
        });
    }

    fn start(&mut self) {
        let Some(roots) = self.roots.clone() else { return };
        let output = PathBuf::from(self.output.trim());
        let items = self.items.clone();
        self.writing = true;
        self.status = "Writing the merged folder…".into();
        self.problems.clear();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Done::Ran(fm::run(&roots, &output, &items)));
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(Done::Planned(Ok(items))) => {
                self.items = items;
                self.status.clear();
                self.rx = None;
            }
            Ok(Done::Planned(Err(e))) => {
                self.roots = None;
                self.status = e;
                self.rx = None;
            }
            Ok(Done::Ran(result)) => {
                self.writing = false;
                self.rx = None;
                match result {
                    Ok(r) => {
                        self.status = format!("Done: {} file(s) written to {}", r.written, self.output.trim());
                        self.problems = r.problems;
                    }
                    Err(e) => self.status = e,
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.writing = false;
                self.rx = None;
                self.status = "The work stopped unexpectedly: preview again".into();
            }
        }
    }

    /// (changed or merged, conflicts in all, conflicts still unresolved)
    fn counts(&self) -> (usize, usize, usize) {
        let files = || self.items.iter().filter(|i| !i.is_dir);
        let changed = files().filter(|i| !matches!(i.state, State::Unchanged | State::Conflict | State::Clash)).count();
        let conflicts = self.items.iter().filter(|i| matches!(i.state, State::Conflict | State::Clash)).count();
        let open = self.items.iter().filter(|i| matches!(i.state, State::Conflict | State::Clash) && i.choice == Choice::Omit).count();
        (changed, conflicts, open)
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let (changed, conflicts, open) = self.counts();
        let name = |p: &str| if p.trim().is_empty() { "Not chosen".to_string() } else { p.to_string() };
        vec![
            ("Original", name(&self.base)),
            ("Left", name(&self.left)),
            ("Right", name(&self.right)),
            ("Output", name(&self.output)),
            ("Changes", changed.to_string()),
            ("Conflicts", format!("{conflicts}, {open} unresolved")),
        ]
    }

    pub fn status_line(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        let (changed, conflicts, open) = self.counts();
        format!("{changed} change(s), {conflicts} conflict(s), {open} unresolved")
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        self.poll(ui.ctx());
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Reload => self.preview(),
                Cmd::Swap if !self.writing => {
                    std::mem::swap(&mut self.left, &mut self.right);
                    self.preview();
                }
                _ => {}
            }
        }
        let idle = !self.writing;
        let mut again = false;
        ui.horizontal_wrapped(|ui| {
            chrome::session_buttons(ui, env, actions, chrome::recent_of("foldermerge", &self.left, &self.right, &self.base));
        });
        for (label, path, input) in [("Original", &mut self.base, true), ("Left", &mut self.left, true), ("Right", &mut self.right, true), ("Output", &mut self.output, false)] {
            ui.horizontal(|ui| {
                ui.add_sized([60.0, 18.0], egui::Label::new(label));
                let w = (ui.available_width() - 90.0).max(120.0);
                let hint = if input { "Folder path" } else { "An empty or new folder for the result" };
                let r = ui.add_enabled(idle, TextEdit::singleline(path).desired_width(w).hint_text(hint));
                if input && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    again = true;
                }
                if ui.add_enabled(idle, egui::Button::new("Browse…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        *path = p.to_string_lossy().into_owned();
                        again |= input;
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(idle, |ui| {
                again |= ui.button("Preview").clicked();
                ui.checkbox(&mut self.show_all, "Show unchanged");
                let ready = self.rx.is_none() && !self.items.is_empty() && !self.output.trim().is_empty();
                if ui.add_enabled(ready, egui::Button::new("Merge into output…")).clicked() {
                    self.confirm = true;
                }
            });
        });
        if again {
            self.problems.clear();
            self.preview();
        }
        ui.separator();
        for p in self.problems.iter().take(6) {
            ui.label(RichText::new(p).size(12.0).color(env.pal.changed_band));
        }
        if self.problems.len() > 6 {
            ui.label(RichText::new(format!("…and {} more", self.problems.len() - 6)).color(env.pal.muted));
        }
        self.list(ui, env, actions);
        self.confirm_window(ui.ctx(), env);
    }

    fn list(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        let show_all = self.show_all;
        let shown: Vec<usize> = (0..self.items.len()).filter(|&i| show_all || (!self.items[i].is_dir && self.items[i].state != State::Unchanged)).collect();
        if shown.is_empty() && self.rx.is_none() && !self.items.is_empty() {
            ui.label("Nothing has changed: the output would be a copy of the folders.");
        }
        let idle = !self.writing;
        let roots = self.roots.clone();
        let row_h = ui.spacing().interact_size.y;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_h, shown.len(), |ui, range| {
            for &i in &shown[range] {
                let item = &mut self.items[i];
                ui.horizontal(|ui| {
                    let color = match item.state {
                        State::Conflict | State::Clash => env.pal.changed_band,
                        State::FromLeft => env.pal.left_band,
                        State::FromRight | State::AutoMerged => env.pal.right_band,
                        _ => env.pal.muted,
                    };
                    ui.add_sized([110.0, row_h], egui::Label::new(RichText::new(state_name(item.state)).color(color)));
                    if matches!(item.state, State::Conflict) {
                        let label = |c: Choice, item: &Item| match c {
                            Choice::Take(From::Base) if item.nodes[0].is_some() => "Use original",
                            Choice::Take(From::Left) if item.nodes[1].is_some() => "Use left",
                            Choice::Take(From::Right) if item.nodes[2].is_some() => "Use right",
                            Choice::Take(From::Left) => "Left (delete)",
                            Choice::Take(From::Right) => "Right (delete)",
                            _ => "Leave out",
                        };
                        ui.add_enabled_ui(idle, |ui| {
                            egui::ComboBox::from_id_salt(("choice", i)).width(100.0).selected_text(label(item.choice, item)).show_ui(ui, |ui| {
                                for c in [Choice::Omit, Choice::Take(From::Left), Choice::Take(From::Right), Choice::Take(From::Base)] {
                                    if c == Choice::Take(From::Base) && item.nodes[0].is_none() {
                                        continue;
                                    }
                                    let text = label(c, item);
                                    ui.selectable_value(&mut item.choice, c, text);
                                }
                            });
                        });
                    }
                    if matches!(item.state, State::Conflict | State::AutoMerged) && item.nodes.iter().all(Option::is_some) {
                        if let Some(roots) = &roots {
                            if ui.small_button("Open in Text Merge").clicked() {
                                let p = [0, 1, 2].map(|k| roots[k].join(&item.rels[k]).to_string_lossy().into_owned());
                                actions.push(Action::OpenRecent(Recent { kind: "merge".into(), base: p[0].clone(), left: p[1].clone(), right: p[2].clone(), ..Default::default() }));
                            }
                        }
                    }
                    ui.add(egui::Label::new(&item.rel).truncate());
                });
            }
        });
    }

    fn confirm_window(&mut self, ctx: &egui::Context, env: &Env) {
        if !self.confirm {
            return;
        }
        let (_, _, open) = self.counts();
        // leaving conflicts out of the result is asked about whatever the setting
        if !env.confirm.merge && open == 0 {
            self.confirm = false;
            self.start();
            return;
        }
        let (mut go, mut cancel) = (false, ctx.input(|i| i.key_pressed(Key::Escape)));
        egui::Window::new("Confirm merge").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.label(format!("Write the merged folder to {}", self.output.trim()));
            ui.label("The original, left and right folders are not changed.");
            if open > 0 {
                ui.label(RichText::new(format!("{open} unresolved conflict(s) will be left out of the result.")).strong().color(env.pal.changed_band));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = ui.button("Merge").clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if go {
            self.confirm = false;
            self.start();
        } else if cancel {
            self.confirm = false;
        }
    }
}
