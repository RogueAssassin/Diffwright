//! The Folder Sync screen: pick two folders and a mode, look at what would happen, then run it.

use crate::sync::{self, Act, Item, Mode, Node, Report};
use crate::{chrome, util, Action, Cmd, Env, Info};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, RichText, ScrollArea, Sense, TextEdit, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

enum Done {
    Scanned(Result<sync::Trees, String>),
    Ran(Report),
}

pub struct SyncTab {
    pub left: String,
    pub right: String,
    mode: Mode,
    contents: bool,
    /// "Keep backups" as ticked in this tab; until then the choice in Options.
    backup: Option<bool>,
    policy: crate::settings::Backups,
    /// The folders of the last scan; a sync acts on these, not on a half-typed path.
    scanned: Option<(PathBuf, PathBuf)>,
    trees: Option<sync::Trees>,
    items: Vec<(Item, bool)>,
    rx: Option<Receiver<Done>>,
    syncing: bool,
    confirm: bool,
    status: String,
    problems: Vec<String>,
    pending: Vec<Cmd>,
}

impl SyncTab {
    pub fn new(left: &str, right: &str) -> Self {
        let mut t = Self {
            left: left.into(),
            right: right.into(),
            mode: Mode::UpdateBoth,
            contents: false,
            backup: None,
            policy: Default::default(),
            scanned: None,
            trees: None,
            items: Vec::new(),
            rx: None,
            syncing: false,
            confirm: false,
            status: String::new(),
            problems: Vec::new(),
            pending: Vec::new(),
        };
        t.preview();
        t
    }

    pub fn title(&self) -> String {
        format!("{} ↔ {} (sync)", util::file_name(&self.left), util::file_name(&self.right))
    }

    /// Files are being changed, so closing should ask first.
    pub fn busy(&self) -> bool {
        self.syncing
    }

    fn preview(&mut self) {
        if self.syncing {
            return;
        }
        self.trees = None;
        self.items.clear();
        self.scanned = None;
        self.rx = None;
        self.confirm = false;
        let (l, r) = (self.left.trim(), self.right.trim());
        if l.is_empty() || r.is_empty() {
            self.status = "Choose two folders to sync".into();
            return;
        }
        let (l, r) = (PathBuf::from(l), PathBuf::from(r));
        self.scanned = Some((l.clone(), r.clone()));
        self.status = "Reading the folders…".into();
        let contents = self.contents;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Done::Scanned(sync::scan(&l, &r, contents)));
        });
    }

    fn replan(&mut self) {
        let Some(t) = &self.trees else { return };
        self.items = sync::plan(t, self.mode).into_iter().map(|i| (i, true)).collect();
        self.confirm = false;
    }

    fn keeps(&self) -> bool {
        self.backup.unwrap_or(self.policy.sync)
    }

    fn start(&mut self) {
        let Some((l, r)) = self.scanned.clone() else { return };
        let backup = if self.keeps() { sync::backup_dir(&self.policy.dir) } else { None };
        if self.keeps() && backup.is_none() {
            self.status = "There is nowhere to keep backups: nothing was changed".into();
            return;
        }
        let items: Vec<Item> = self.items.iter().filter(|i| i.1).map(|i| i.0.clone()).collect();
        self.syncing = true;
        self.status = "Syncing…".into();
        self.problems.clear();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let mut report = sync::run(&l, &r, &items, backup.as_deref());
            // a run that kept nothing leaves no empty folder behind
            if let Some(dir) = backup.filter(|d| std::fs::remove_dir(d).is_err() && d.exists()) {
                report.problems.push(format!("Replaced and deleted files were kept in {}", dir.display()));
            }
            let _ = tx.send(Done::Ran(report));
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        match rx.try_recv() {
            Ok(Done::Scanned(Ok(t))) => {
                self.rx = None;
                self.trees = Some(t);
                self.replan();
                // keep the result of a sync that has just finished
                if !self.status.starts_with("Done") {
                    self.status.clear();
                }
            }
            Ok(Done::Scanned(Err(e))) => {
                self.rx = None;
                self.scanned = None;
                self.status = e;
            }
            Ok(Done::Ran(report)) => {
                self.rx = None;
                self.syncing = false;
                let done = format!("Done: {} copied, {} deleted", report.copied, report.deleted);
                self.preview();
                self.status = done;
                self.problems = report.problems;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                self.syncing = false;
                self.status = "The work stopped unexpectedly: preview again".into();
            }
        }
    }

    /// Ticked items: copies to the right, to the left, deletions; and all conflicts.
    fn counts(&self) -> [usize; 4] {
        let mut n = [0; 4];
        for (i, on) in &self.items {
            match i.act {
                Act::Conflict => n[3] += 1,
                _ if !on => {}
                Act::CopyRight => n[0] += 1,
                Act::CopyLeft => n[1] += 1,
                Act::DeleteRight | Act::DeleteLeft => n[2] += 1,
            }
        }
        n
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    pub fn info(&self) -> Info {
        let [r, l, d, c] = self.counts();
        vec![
            ("Left folder", self.left.clone()),
            ("Right folder", self.right.clone()),
            ("Mode", self.mode.name().to_string()),
            ("To copy", format!("{r} to the right, {l} to the left")),
            ("To delete", d.to_string()),
            ("Conflicts", c.to_string()),
        ]
    }

    pub fn status_line(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        let [r, l, d, c] = self.counts();
        if self.trees.is_some() && self.items.is_empty() {
            return "Nothing to do with this mode".into();
        }
        format!("{r} to copy right, {l} to copy left, {d} to delete, {c} conflict(s)")
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        self.policy.clone_from(&env.backups);
        self.poll(ui.ctx());
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Reload => self.preview(),
                Cmd::Swap if !self.syncing => {
                    std::mem::swap(&mut self.left, &mut self.right);
                    self.preview();
                }
                _ => {}
            }
        }
        let idle = !self.syncing;
        let mut again = false;
        ui.horizontal_wrapped(|ui| {
            chrome::session_buttons(ui, env, actions, chrome::recent_of("sync", &self.left, &self.right, ""));
        });
        for right in [false, true] {
            ui.horizontal(|ui| {
                ui.add_sized([40.0, 18.0], egui::Label::new(if right { "Right" } else { "Left" }));
                let path = if right { &mut self.right } else { &mut self.left };
                let w = (ui.available_width() - 90.0).max(120.0);
                let r = ui.add_enabled(idle, TextEdit::singleline(path).desired_width(w).hint_text("Folder path"));
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    again = true;
                }
                if ui.add_enabled(idle, egui::Button::new("Browse…")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        *path = p.to_string_lossy().into_owned();
                        again = true;
                    }
                }
            });
        }
        let mut replan = false;
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(idle, |ui| {
                egui::ComboBox::from_id_salt("sync_mode").selected_text(self.mode.name()).show_ui(ui, |ui| {
                    for m in Mode::ALL {
                        replan |= ui.selectable_value(&mut self.mode, m, m.name()).on_hover_text(m.explain()).changed();
                    }
                });
                again |= ui.checkbox(&mut self.contents, "Compare contents").on_hover_text("Off: files of the same size and time count as the same").changed();
                let mut keep = self.keeps();
                if ui.checkbox(&mut keep, "Keep backups").on_hover_text("Copy whatever is replaced or deleted into the backup folder first (Options > Backups)").changed() {
                    self.backup = Some(keep);
                }
                again |= ui.button("Preview").clicked();
                let ready = self.rx.is_none() && self.items.iter().any(|i| i.1 && i.0.act != Act::Conflict);
                if ui.add_enabled(ready, egui::Button::new("Sync…")).clicked() {
                    self.confirm = true;
                }
            });
        });
        ui.label(RichText::new(self.mode.explain()).size(12.0).color(env.pal.muted));
        if replan {
            self.status.clear();
            self.replan();
        }
        if again {
            self.status.clear();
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
        self.list(ui, env);
        self.confirm_window(ui.ctx(), env);
    }

    fn list(&mut self, ui: &mut egui::Ui, env: &Env) {
        let row_h = env.font + 10.0;
        let font = FontId::proportional(env.font - 1.0);
        let idle = !self.syncing;
        ScrollArea::vertical().auto_shrink(false).show_rows(ui, row_h, self.items.len(), |ui, range| {
            for i in range {
                let (item, on) = &mut self.items[i];
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
                if item.act != Act::Conflict {
                    let b = Rect::from_min_size(rect.min + Vec2::new(4.0, 2.0), Vec2::new(20.0, row_h - 4.0));
                    ui.add_enabled_ui(idle, |ui| ui.put(b, egui::Checkbox::without_text(on)));
                }
                let (word, color) = match item.act {
                    Act::CopyRight => ("Copy  →", env.pal.right_band),
                    Act::CopyLeft => ("←  Copy", env.pal.left_band),
                    Act::DeleteRight => ("Delete right", env.pal.changed_band),
                    Act::DeleteLeft => ("Delete left", env.pal.changed_band),
                    Act::Conflict => ("Conflict", env.pal.arrow),
                };
                let p = ui.painter();
                p.text(Pos2::new(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, word, font.clone(), color);
                let side = |n: Option<Node>| match n {
                    None => "—".to_string(),
                    Some(n) if n.is_dir => "folder".to_string(),
                    Some(n) => format!("{}  {}", util::human_size(n.size), util::fmt_time(n.mtime)),
                };
                let name_x = rect.left() + 130.0;
                let right_x = rect.right() - 8.0;
                let sizes = rect.width() > 640.0;
                let name_end = if sizes { right_x - 390.0 } else { right_x };
                let shown: Color32 = if *on { ui.visuals().text_color() } else { env.pal.muted };
                p.with_clip_rect(Rect::from_min_max(Pos2::new(name_x, rect.top()), Pos2::new(name_end, rect.bottom())))
                    .text(Pos2::new(name_x, rect.center().y), Align2::LEFT_CENTER, &item.lrel, font.clone(), shown);
                if sizes {
                    p.text(Pos2::new(right_x - 195.0, rect.center().y), Align2::RIGHT_CENTER, side(item.left), font.clone(), env.pal.muted);
                    p.text(Pos2::new(right_x, rect.center().y), Align2::RIGHT_CENTER, side(item.right), font.clone(), env.pal.muted);
                }
            }
        });
    }

    fn confirm_window(&mut self, ctx: &egui::Context, env: &Env) {
        if !self.confirm {
            return;
        }
        let [r, l, d, _] = self.counts();
        // deleting with no backup kept is asked about whatever the setting
        if !env.confirm.sync && (self.keeps() || d == 0) {
            self.confirm = false;
            self.start();
            return;
        }
        let (mut go, mut cancel) = (false, ctx.input(|i| i.key_pressed(Key::Escape)));
        egui::Window::new("Confirm sync").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            if let Some((left, right)) = &self.scanned {
                ui.label(format!("Left:  {}", left.display()));
                ui.label(format!("Right: {}", right.display()));
            }
            ui.add_space(6.0);
            ui.label(format!("Copy {r} to the right and {l} to the left."));
            if d > 0 {
                ui.label(RichText::new(format!("Delete {d} file(s) and folder(s).")).strong().color(env.pal.changed_band));
            }
            ui.label(if self.keeps() { "Replaced and deleted files are kept as backups." } else { "No backups: what is replaced or deleted is gone for good." });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                go = ui.button("Sync").clicked();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_backup_choices_from_options() {
        let ctx = egui::Context::default();
        crate::theme::load_fonts(&ctx);
        let env = Env {
            keys: Default::default(),
            pal: util::palette(true),
            font: 14.0,
            line_numbers: true,
            dark: true,
            recent: Default::default(),
            sessions: Vec::new(),
            recent_runs: Vec::new(),
            confirm: Default::default(),
            backups: crate::settings::Backups { sync: false, dir: "somewhere".into(), ..Default::default() },
            auto_indent: true,
        };
        let mut tab = SyncTab::new("", "");
        assert!(tab.keeps());
        ctx.run_ui(Default::default(), |ui| tab.ui(ui, &env, &mut Vec::new())).textures_delta.clear();
        assert!(!tab.keeps());
        assert_eq!(tab.policy.dir, "somewhere");
    }
}