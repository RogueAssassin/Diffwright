//! The About window, laid out like Linewright's.

use crate::App;
use eframe::egui::{self, RichText, Vec2};

pub const AUTHOR: &str = "Stephen Feil (RogueAssassin)";
pub const AUTHOR_URL: &str = "https://github.com/RogueAssassin";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const BUILD_DATE: &str = env!("DW_BUILD_DATE");
pub const TARGET: &str = env!("DW_TARGET");
pub const PROFILE: &str = env!("DW_PROFILE");

impl App {
    pub(crate) fn about_ui(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let t = self.theme.clone();
        let mut open = true;
        egui::Window::new("About Diffwright").open(&mut open).collapsible(false).resizable(false).default_width(440.0).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new("Diffwright File Compare").size(26.0).strong().color(t.accent));
                ui.label(RichText::new(format!("Version {VERSION}")).size(14.0).color(t.foreground));
                ui.add_space(6.0);
                ui.label(RichText::new("Developed by").size(12.0).color(t.chrome_text));
                ui.label(RichText::new(AUTHOR).size(15.0).strong().color(t.foreground));
                ui.hyperlink_to(RichText::new("github.com/RogueAssassin").size(13.0), AUTHOR_URL);
            });
            ui.add_space(10.0);
            ui.separator();
            ui.label(RichText::new(
                "A free file and folder comparison tool: side-by-side text with in-line highlights, \
                 folder trees, byte and picture comparison, and three-way merge. No account, no licence \
                 key, no nag screens. An independent project, not affiliated with any other compare product.",
            ).size(12.5).color(t.foreground));
            ui.add_space(8.0);
            egui::Grid::new("about-facts").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.label(RichText::new(k).size(12.0).color(t.chrome_text));
                    ui.label(RichText::new(v).size(12.0).color(t.foreground));
                    ui.end_row();
                };
                row(ui, "Version", VERSION.to_string());
                row(ui, "Built", format!("{BUILD_DATE} ({PROFILE})"));
                row(ui, "For", format!("{TARGET} · running on {} {}", std::env::consts::OS, std::env::consts::ARCH));
                row(ui, "Settings", crate::settings::config_dir().map(|p| p.display().to_string()).unwrap_or_default());
                row(ui, "Network", "Nothing is sent or downloaded".to_string());
                row(ui, "Made with", "Rust, egui 0.38".to_string());
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Copy version details").clicked() {
                    ui.ctx().copy_text(format!("Diffwright {VERSION} ({BUILD_DATE}, {PROFILE}, {TARGET}) on {} {}", std::env::consts::OS, std::env::consts::ARCH));
                }
                if ui.button("Open GitHub page").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(AUTHOR_URL));
                }
            });
        });
        self.show_about = open;
    }
}
