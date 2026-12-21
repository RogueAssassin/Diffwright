//! The Options window: general settings, then one page for each tool.
//!
//! Pages for tools that are not built yet say so, so the list already shows everything the program will offer
//! and the settings each one gets have somewhere to go.

use crate::tools::{self, TOOLS};
use crate::{foldercmp, App};
use eframe::egui::{self, RichText};

fn page_button(ui: &mut egui::Ui, current: &mut &'static str, id: &'static str, label: &str) {
    if ui.selectable_label(*current == id, label).clicked() {
        *current = id;
    }
}

impl App {
    pub(crate) fn options_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        egui::Window::new("Options").open(&mut open).collapsible(false).default_size([740.0, 500.0]).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    ui.set_min_height(400.0);
                    page_button(ui, &mut self.options_page, "general", "General");
                    ui.add_space(8.0);
                    ui.label(RichText::new("Tools").size(11.5).color(self.theme.chrome_text));
                    for tool in TOOLS.iter() {
                        page_button(ui, &mut self.options_page, tool.id, tool.title);
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_min_width(500.0);
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.options_page_ui(ui, ctx));
                });
            });
        });
        self.show_settings = open;
    }

    fn options_page_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let muted = self.theme.chrome_text;
        let page = self.options_page;
        match page {
            "general" => {
                ui.label(RichText::new("Appearance").strong());
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.settings.dark, true, "Dark");
                    ui.radio_value(&mut self.settings.dark, false, "Light");
                });
                ui.horizontal(|ui| {
                    ui.label("Text size:");
                    ui.add(egui::Slider::new(&mut self.settings.font_size, 10.0..=24.0).step_by(1.0));
                });
                ui.checkbox(&mut self.settings.show_line_numbers, "Show line numbers");
                ui.checkbox(&mut self.settings.show_sidebar, "Show the side bar");
                ui.checkbox(&mut self.settings.show_info, "Show the information panel");
                ui.checkbox(&mut self.settings.show_log, "Show the log under folder comparisons");
                ui.separator();
                ui.label(RichText::new("Home and sessions").strong());
                ui.checkbox(&mut self.settings.record_recent, "Keep an Auto-saved list of the comparisons I open");
                ui.add_enabled_ui(self.settings.record_recent, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Keep up to:");
                        ui.add(egui::DragValue::new(&mut self.settings.recent_limit).range(1..=100));
                    });
                });
                ui.checkbox(&mut self.settings.show_home_keys, "List the keyboard shortcuts on Home");
                ui.horizontal(|ui| {
                    if ui.button("Clear the Auto-saved list").clicked() {
                        self.settings.recent.clear();
                        self.home_sel = None;
                    }
                    if ui.button("Forget saved sessions").clicked() {
                        self.settings.sessions.clear();
                        self.home_sel = None;
                    }
                });
                ui.separator();
                ui.label(RichText::new("Updates").strong());
                let mut on = self.settings.check_updates;
                if ui.checkbox(&mut on, "Check for a newer version when the program starts").on_hover_text("Off by default. Sends one request to GitHub with only the program name and version.").changed() {
                    self.run(ctx, "update_auto");
                }
            }
            "text" => {
                ui.label(RichText::new("New text comparisons").strong());
                ui.checkbox(&mut self.settings.ignore_unimportant, "Ignore unimportant differences");
                ui.add_enabled_ui(self.settings.ignore_unimportant, |ui| {
                    ui.checkbox(&mut self.settings.ignore_case, "Case");
                    ui.checkbox(&mut self.settings.ignore_edge_ws, "Spaces at line edges");
                    ui.checkbox(&mut self.settings.ignore_all_ws, "All spaces");
                    ui.checkbox(&mut self.settings.ignore_blank_lines, "Blank lines");
                });
                ui.checkbox(&mut self.settings.patience, "Use the patience algorithm");
                ui.horizontal(|ui| {
                    ui.label("Number of context lines:");
                    ui.add(egui::DragValue::new(&mut self.settings.context_lines).range(0..=50));
                });
                ui.separator();
                ui.label(RichText::new("Appearance of new comparisons").strong());
                ui.checkbox(&mut self.settings.syntax_default, "Colour keywords, strings and comments");
                ui.checkbox(&mut self.settings.show_ws_default, "Show spaces and tabs as marks");
            }
            "folder" => {
                ui.label(RichText::new("New folder comparisons").strong());
                foldercmp::rules_ui(ui, &mut self.settings.folder);
            }
            other => {
                let Some(tool) = tools::by_id(other) else { return };
                ui.label(RichText::new(tool.title).strong());
                ui.label(RichText::new(tool.desc).color(muted));
                ui.add_space(8.0);
                if tool.kind.is_some() {
                    ui.label("This tool has no settings of its own yet; it follows the General page.");
                } else {
                    ui.label(RichText::new(format!("Planned: {}.", tool.planned)).color(self.theme.warm));
                    ui.label("Its options will be listed on this page when the tool arrives.");
                }
            }
        }
    }
}
