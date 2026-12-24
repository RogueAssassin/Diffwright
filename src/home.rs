//! The Home tab: a tree of sessions on the left; the chosen session's details and a grid of every tool on the right.

use crate::chrome;
use crate::settings::{now_secs, Recent};
use crate::tools::{self, TOOLS};
use crate::{util, Action, App};
use eframe::egui::{self, Panel, RichText, Sense, TextEdit, Vec2};

/// What is picked in the Sessions tree.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum HomeSel {
    Tool(&'static str),
    Saved(usize),
    Recent(usize),
}

const DAY: u64 = 86_400;

/// Which auto-saved group an entry belongs to, by how long ago it was opened.
pub(crate) fn age_group(now: u64, when: u64) -> usize {
    if when == 0 || when > now {
        return 3;
    }
    match (now / DAY).saturating_sub(when / DAY) {
        0 => 0,
        1 => 1,
        2..=6 => 2,
        _ => 3,
    }
}

const GROUPS: [&str; 4] = ["Today", "Yesterday", "Within the last 6 days", "More than 6 days ago"];

pub(crate) fn label_for(r: &Recent) -> String {
    let (l, r2) = (util::file_name(&r.left), util::file_name(&r.right));
    match (l.is_empty(), r2.is_empty()) {
        (_, true) => l.to_string(),
        (true, _) => r2.to_string(),
        _ if l == r2 => l.to_string(),
        _ => format!("{l} ↔ {r2}"),
    }
}

impl App {
    fn session_for(&self, sel: &HomeSel) -> Option<(String, Recent)> {
        match sel {
            HomeSel::Saved(i) => self.settings.sessions.get(*i).map(|s| (s.name.clone(), s.recent.clone())),
            HomeSel::Recent(i) => self.settings.recent.get(*i).map(|r| (label_for(r), r.clone())),
            HomeSel::Tool(_) => None,
        }
    }

    fn tree(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = self.theme.clone();
        ui.add_space(4.0);
        ui.label(RichText::new("Sessions").strong().size(14.0));
        ui.add_space(4.0);
        Panel::bottom(ui.scope_id().with("home_filter")).show_separator_line(false).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("+").on_hover_text("Start a new session of the selected kind").clicked() {
                    match &self.home_sel {
                        Some(HomeSel::Tool(id)) => {
                            if let Some(tool) = tools::by_id(id) {
                                actions.push(open_tool(tool));
                            }
                        }
                        _ => actions.push(Action::New(crate::Kind::Text)),
                    }
                }
                let can_delete = matches!(self.home_sel, Some(HomeSel::Saved(_) | HomeSel::Recent(_)));
                if ui.add_enabled(can_delete, egui::Button::new("−")).on_hover_text("Remove the selected session from the list").clicked() {
                    match self.home_sel.take() {
                        Some(HomeSel::Saved(i)) => actions.push(Action::DeleteSession(i)),
                        Some(HomeSel::Recent(i)) => actions.push(Action::DeleteRecent(i)),
                        other => self.home_sel = other,
                    }
                }
                ui.add(TextEdit::singleline(&mut self.home_filter).hint_text("Filter").desired_width(f32::INFINITY));
            });
        });
        let filter = self.home_filter.trim().to_lowercase();
        let shown = |s: &str| filter.is_empty() || s.to_lowercase().contains(&filter);
        let now = now_secs();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            egui::CollapsingHeader::new("New").default_open(true).show(ui, |ui| {
                for tool in TOOLS.iter().filter(|tl| shown(tl.title)) {
                    let sel = self.home_sel == Some(HomeSel::Tool(tool.id));
                    let r = tree_row(ui, &t, Some(tool.color), tool.title, sel, tool.kind.is_none());
                    if r.clicked() {
                        self.home_sel = Some(HomeSel::Tool(tool.id));
                    }
                    if r.double_clicked() {
                        actions.push(open_tool(tool));
                    }
                }
            });
            if !self.settings.sessions.is_empty() {
                egui::CollapsingHeader::new("Saved").default_open(true).show(ui, |ui| {
                    for i in 0..self.settings.sessions.len() {
                        let s = &self.settings.sessions[i];
                        if !shown(&s.name) {
                            continue;
                        }
                        let color = tools::by_id(&kind_tool_id(&s.recent.kind)).map(|t| t.color);
                        let r = tree_row(ui, &t, color, &s.name, self.home_sel == Some(HomeSel::Saved(i)), false).on_hover_text(format!("{}\n{}", s.recent.left, s.recent.right));
                        let open = s.recent.clone();
                        if r.clicked() {
                            self.home_sel = Some(HomeSel::Saved(i));
                        }
                        if r.double_clicked() {
                            actions.push(Action::OpenRecent(open));
                        }
                    }
                });
            }
            if self.settings.record_recent {
                egui::CollapsingHeader::new("Auto-saved").default_open(true).show(ui, |ui| {
                    if self.settings.recent.is_empty() {
                        ui.label(RichText::new("Comparisons you open are listed here.").size(12.0).color(t.chrome_text));
                    }
                    for (g, name) in GROUPS.iter().enumerate() {
                        let items: Vec<usize> = (0..self.settings.recent.len())
                            .filter(|&i| age_group(now, self.settings.recent[i].when) == g && shown(&label_for(&self.settings.recent[i])))
                            .collect();
                        if items.is_empty() {
                            continue;
                        }
                        egui::CollapsingHeader::new(*name).default_open(g < 3).show(ui, |ui| {
                            for i in items {
                                let rec = &self.settings.recent[i];
                                let color = tools::by_id(&kind_tool_id(&rec.kind)).map(|t| t.color);
                                let r = tree_row(ui, &t, color, &label_for(rec), self.home_sel == Some(HomeSel::Recent(i)), false).on_hover_text(format!("{}\n{}", rec.left, rec.right));
                                let open = rec.clone();
                                if r.clicked() {
                                    self.home_sel = Some(HomeSel::Recent(i));
                                }
                                if r.double_clicked() {
                                    actions.push(Action::OpenRecent(open));
                                }
                            }
                        });
                    }
                });
            }
        });
    }

    fn details(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = self.theme.clone();
        let Some(sel) = self.home_sel.clone() else {
            ui.add_space(8.0);
            ui.label(RichText::new("Pick a session on the left, or start a new one below.").color(t.chrome_text));
            return;
        };
        ui.add_space(8.0);
        match sel {
            HomeSel::Tool(id) => {
                if let Some(tool) = tools::by_id(id) {
                    ui.label(RichText::new(tool.title).size(17.0).strong());
                    ui.label(RichText::new(tool.desc).color(t.chrome_text));
                    ui.add_space(6.0);
                    if tool.kind.is_some() {
                        if ui.button("Start").clicked() {
                            actions.push(open_tool(tool));
                        }
                    } else {
                        ui.label(RichText::new(format!("Planned: {}", tool.planned)).color(t.warm));
                    }
                }
            }
            other => {
                let Some((name, rec)) = self.session_for(&other) else {
                    self.home_sel = None;
                    return;
                };
                ui.label(RichText::new(name).size(17.0).strong());
                for p in [&rec.base, &rec.left, &rec.right] {
                    if !p.is_empty() {
                        ui.label(RichText::new(p).size(12.0).color(t.chrome_text));
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Open").clicked() {
                        actions.push(Action::OpenRecent(rec.clone()));
                    }
                    if ui.button("Edit paths").on_hover_text("Put the paths in the quick compare boxes below to change them first").clicked() {
                        self.quick_left = rec.left.clone();
                        self.quick_right = rec.right.clone();
                    }
                });
            }
        }
    }

    pub(crate) fn home(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = self.theme.clone();
        let fill = egui::Frame::default().fill(t.sidebar).inner_margin(egui::Margin::symmetric(8, 4));
        Panel::left(ui.scope_id().with("home_tree")).resizable(true).default_size(290.0).size_range(210.0..=520.0).frame(fill).show_separator_line(false).show(ui, |ui| self.tree(ui, actions));
        egui::CentralPanel::default().frame(egui::Frame::default().inner_margin(egui::Margin::symmetric(14, 4))).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.details(ui, actions);
                ui.add_space(26.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Drag folders or files onto a session icon").color(t.chrome_text));
                    ui.label(RichText::new("or click a session icon to begin:").size(12.0).color(t.chrome_text));
                });
                ui.add_space(12.0);
                let mut hover = None;
                let per_row = ((ui.available_width() / 142.0) as usize).clamp(2, 6);
                for row in TOOLS.chunks(per_row) {
                    let tile_w = 150.0_f32;
                    let pad = ((ui.available_width() - tile_w * row.len() as f32) / 2.0).max(0.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(pad);
                        for tool in row {
                            let r = chrome::tool_tile(ui, &t, tool, self.home_sel == Some(HomeSel::Tool(tool.id))).on_hover_text(tool.desc);
                            if r.hovered() {
                                hover = Some(tool.id);
                            }
                            if r.clicked() {
                                self.home_sel = Some(HomeSel::Tool(tool.id));
                                actions.push(open_tool(tool));
                            }
                        }
                    });
                }
                self.home_hover = hover;

                ui.add_space(26.0);
                chrome::heading(ui, "Quick compare", &t);
                for (idx, label) in [(0, "Left"), (1, "Right")] {
                    ui.horizontal(|ui| {
                        ui.add_sized([40.0, 20.0], egui::Label::new(label));
                        let w = (ui.available_width() - 150.0).max(80.0);
                        let field = if idx == 0 { &mut self.quick_left } else { &mut self.quick_right };
                        ui.add(TextEdit::singleline(field).desired_width(w).hint_text("Type, browse or drop a path"));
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
                ui.horizontal(|ui| {
                    if ui.add_enabled(ready, egui::Button::new("Compare")).clicked() {
                        let (l, r) = (self.quick_left.trim().to_string(), self.quick_right.trim().to_string());
                        self.open_auto(&l, &r);
                    }
                    if ui.link("Try a sample comparison").clicked() {
                        actions.push(Action::Demo(crate::Kind::Text));
                    }
                });

                if self.settings.show_home_keys {
                    ui.add_space(18.0);
                    egui::CollapsingHeader::new("Keyboard shortcuts").default_open(false).show(ui, |ui| {
                        egui::Grid::new("keys").num_columns(2).spacing([24.0, 2.0]).show(ui, |ui| {
                            for (what, ids) in [
                                ("Next / previous difference", &["next", "prev"][..]),
                                ("Find / next / previous match", &["find", "find_next", "find_prev"]),
                                ("Go to line", &["goto_line"]),
                                ("Undo / redo", &["undo", "redo"]),
                                ("Copy difference to right / left", &["copy_right", "copy_left"]),
                                ("Open files / folders", &["open_files", "open_folders"]),
                                ("Save left / right", &["save_left", "save_right"]),
                                ("Reload", &["reload"]),
                                ("Side bar / full screen", &["sidebar", "full_screen"]),
                            ] {
                                let keys: Vec<String> = ids.iter().map(|id| Some(crate::keys::label(id, &self.settings.keys)).filter(|k| !k.is_empty()).unwrap_or_else(|| "none".into())).collect();
                                let keys = keys.join(" / ");
                                ui.label(RichText::new(what).size(12.0));
                                ui.label(RichText::new(keys).size(12.0).color(t.chrome_text));
                                ui.end_row();
                            }
                        });
                    });
                }
            });
        });
    }
}

fn kind_tool_id(kind: &str) -> String {
    crate::Kind::from_key(kind).map(|k| tools::by_kind(k).id.to_string()).unwrap_or_default()
}

/// The action a tool's icon or Start button means: open it, or say where it is in the plan.
pub(crate) fn open_tool(tool: &tools::Tool) -> Action {
    match tool.kind {
        Some(k) => Action::New(k),
        None => Action::Notice(format!("{} is planned: {}.", tool.title, tool.planned)),
    }
}

/// One line of the tree: a small coloured square, then the name.
fn tree_row(ui: &mut egui::Ui, t: &crate::theme::Theme, color: Option<egui::Color32>, text: &str, selected: bool, dim: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::click());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if selected {
        p.rect_filled(rect, 4.0, t.accent.gamma_multiply(0.2));
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, t.popup_selected.gamma_multiply(0.5));
    }
    let dot = egui::Rect::from_center_size(egui::pos2(rect.left() + 9.0, rect.center().y), Vec2::splat(11.0));
    p.rect_filled(dot, 3.0, color.unwrap_or(t.chrome_text).gamma_multiply(if dim { 0.5 } else { 1.0 }));
    let fg = if dim { t.chrome_text } else { t.foreground };
    p.text(egui::pos2(rect.left() + 22.0, rect.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(13.0), fg);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_saved_entries_group_by_age() {
        let now = 50 * DAY + 3_600;
        assert_eq!(age_group(now, now - 60), 0);
        assert_eq!(age_group(now, 49 * DAY + 10), 1);
        assert_eq!(age_group(now, 46 * DAY), 2);
        assert_eq!(age_group(now, 40 * DAY), 3);
        assert_eq!(age_group(now, 0), 3, "entries from before times were kept go last");
    }

    #[test]
    fn session_labels_use_file_names() {
        let r = |l: &str, rt: &str| Recent { left: l.into(), right: rt.into(), ..Default::default() };
        assert_eq!(label_for(&r("/a/Skin.cs", "/b/Skin.cs")), "Skin.cs");
        assert_eq!(label_for(&r("a.txt", "b.txt")), "a.txt ↔ b.txt");
        assert_eq!(label_for(&r("a.txt", "")), "a.txt");
    }
}
