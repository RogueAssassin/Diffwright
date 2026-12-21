//! The Home tab: start a comparison, drop two paths, or reopen a recent one.

use crate::chrome;
use crate::panels::KINDS;
use crate::{util, Action, App, Kind};
use eframe::egui::{self, RichText};

impl App {
    pub(crate) fn home(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = self.theme.clone();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width().min(720.0);
            let pad = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.add_space(20.0);
                    ui.label(RichText::new("Diffwright").size(30.0).strong().color(t.accent));
                    ui.label(RichText::new("Compare and merge files and folders.").color(t.chrome_text));

                    ui.add_space(18.0);
                    chrome::heading(ui, "Compare two files or folders", &t);
                    for (idx, label) in [(0, "Left"), (1, "Right")] {
                        ui.horizontal(|ui| {
                            ui.add_sized([40.0, 20.0], egui::Label::new(label));
                            let w = (ui.available_width() - 150.0).max(80.0);
                            let field = if idx == 0 { &mut self.quick_left } else { &mut self.quick_right };
                            ui.add(egui::TextEdit::singleline(field).desired_width(w).hint_text("Type, browse or drop a path"));
                            if ui.button("File…").clicked() {
                                if let Some(p) = rfd::FileDialog::new().pick_file() {
                                    *field = p.to_string_lossy().into_owned();
                                }
                            }
                            if ui.button("Folder…").clicked() {
                                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                    *field = p.to_string_lossy().into_owned();
                                }
                            }
                        });
                    }
                    let ready = !self.quick_left.trim().is_empty() && !self.quick_right.trim().is_empty();
                    if ui.add_enabled(ready, egui::Button::new("Compare")).clicked() {
                        let (l, r) = (self.quick_left.trim().to_string(), self.quick_right.trim().to_string());
                        self.open_auto(&l, &r);
                    }

                    ui.add_space(18.0);
                    chrome::heading(ui, "Start a comparison", &t);
                    for (k, title, desc) in KINDS {
                        ui.horizontal(|ui| {
                            ui.allocate_ui(egui::vec2(180.0, 24.0), |ui| {
                                if chrome::row(ui, &t, Some(k), title, false, false).clicked() {
                                    actions.push(Action::New(k));
                                }
                            });
                            ui.label(RichText::new(desc).size(12.0).color(t.chrome_text));
                        });
                    }
                    if ui.link("Try a sample comparison").clicked() {
                        actions.push(Action::Demo(Kind::Text));
                    }

                    ui.add_space(18.0);
                    chrome::heading(ui, "Recent", &t);
                    if self.settings.recent.is_empty() {
                        ui.label(RichText::new("Your comparisons will be listed here.").size(12.0).color(t.chrome_text));
                    }
                    for r in &self.settings.recent {
                        let name = format!("{} ↔ {}", util::file_name(&r.left), util::file_name(&r.right));
                        let kind = Kind::from_key(&r.kind);
                        if chrome::row(ui, &t, kind, &name, false, false).on_hover_text(format!("{}\n{}", r.left, r.right)).clicked() {
                            actions.push(Action::OpenRecent(r.clone()));
                        }
                    }

                    ui.add_space(18.0);
                    chrome::heading(ui, "Shortcuts", &t);
                    egui::Grid::new("keys").num_columns(2).spacing([24.0, 2.0]).show(ui, |ui| {
                        for (what, keys) in [
                            ("Next / previous difference", "F8 / F7"),
                            ("Find / next / previous match", "Ctrl+F / F3 / Shift+F3"),
                            ("Go to line", "Ctrl+G"),
                            ("Copy difference to right / left", "Alt+Right / Alt+Left"),
                            ("Open files / folders", "Ctrl+O / Ctrl+Shift+O"),
                            ("Save left / right", "Ctrl+S / Ctrl+Shift+S"),
                            ("Reload", "F5"),
                            ("Side bar / full screen", "Ctrl+B / F11"),
                        ] {
                            ui.label(RichText::new(what).size(12.0));
                            ui.label(RichText::new(keys).size(12.0).color(t.chrome_text));
                            ui.end_row();
                        }
                    });
                });
            });
        });
    }
}
