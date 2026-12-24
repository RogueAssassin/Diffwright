//! The panels around a comparison: menus, icon strip, sidebar with its information panel,
//! tabs, status bar and the confirm dialog.

use crate::chrome::{self, Icon};
use crate::{mods, Action, App, Cmd, Kind};
use eframe::egui::{self, Align2, Color32, FontId, Key, KeyboardShortcut, Modifiers, Panel, RichText, Sense, Vec2};

const MENU_W: f32 = 250.0;

pub const KINDS: [(Kind, &str, &str); 12] = [
    (Kind::Text, "Text Compare", "Side-by-side lines, in-line highlights, copy and edit"),
    (Kind::Folder, "Folder Compare", "Two folder trees; copy, delete and open differences"),
    (Kind::Hex, "Hex Compare", "The exact bytes that differ in any file"),
    (Kind::Image, "Picture Compare", "Side by side, difference map and overlay"),
    (Kind::Merge, "Text Merge", "Two edits of one original, with conflicts to resolve"),
    (Kind::Table, "Table Compare", "CSV and other delimited tables, cell by cell"),
    (Kind::Edit, "Text Edit", "Open and edit one text file"),
    (Kind::Sync, "Folder Sync", "Bring two folders in line, after a preview"),
    (Kind::FolderMerge, "Folder Merge", "Merge two folders against their common original"),
    (Kind::Version, "Version Compare", "Version details of two programs or libraries"),
    (Kind::Media, "Media Compare", "Tags and properties of audio and picture files"),
    (Kind::Registry, "Registry Compare", "Two .reg files or registry keys, value by value"),
];

/// Every command with a key: the keys, the command and how the menu shows them.
const SHORTCUTS: [(Modifiers, Key, &str, &str); 26] = [
    (Modifiers::COMMAND, Key::N, "new_text", "Ctrl+N"),
    // the Shift forms come first, as egui lets an extra Shift match the plain form
    (Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::O, "open_folders", "Ctrl+Shift+O"),
    (Modifiers::COMMAND, Key::O, "open_files", "Ctrl+O"),
    (Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S, "save_right", "Ctrl+Shift+S"),
    (Modifiers::COMMAND, Key::S, "save_left", "Ctrl+S"),
    (Modifiers::COMMAND, Key::W, "close_tab", "Ctrl+W"),
    (Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::T, "reopen", "Ctrl+Shift+T"),
    (Modifiers::ALT, Key::ArrowRight, "copy_right", "Alt+Right"),
    (Modifiers::ALT, Key::ArrowLeft, "copy_left", "Alt+Left"),
    (Modifiers::NONE, Key::F8, "next", "F8"),
    (Modifiers::NONE, Key::F7, "prev", "F7"),
    (Modifiers::ALT, Key::ArrowDown, "next", "F8"),
    (Modifiers::ALT, Key::ArrowUp, "prev", "F7"),
    (Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z, "redo", "Ctrl+Y"),
    (Modifiers::COMMAND, Key::Z, "undo", "Ctrl+Z"),
    (Modifiers::COMMAND, Key::Y, "redo", "Ctrl+Y"),
    (Modifiers::COMMAND, Key::F, "find", "Ctrl+F"),
    (Modifiers::SHIFT, Key::F3, "find_prev", "Shift+F3"),
    (Modifiers::NONE, Key::F3, "find_next", "F3"),
    (Modifiers::COMMAND, Key::G, "goto_line", "Ctrl+G"),
    (Modifiers::NONE, Key::F5, "reload", "F5"),
    (Modifiers::COMMAND, Key::B, "sidebar", "Ctrl+B"),
    (Modifiers::NONE, Key::F11, "full_screen", "F11"),
    (Modifiers::COMMAND, Key::Equals, "larger", "Ctrl+="),
    (Modifiers::COMMAND, Key::Minus, "smaller", "Ctrl+-"),
    (Modifiers::COMMAND, Key::Num0, "text_reset", "Ctrl+0"),
];

fn keys_for(id: &str) -> &'static str {
    SHORTCUTS.iter().find(|s| s.2 == id).map(|s| s.3).unwrap_or("")
}

/// Which comparisons a command means something for; others are greyed out in the menus.
pub fn applies(id: &str, kind: Option<Kind>) -> bool {
    use Kind::*;
    match id {
        "save_left" | "save_right" | "find" | "find_next" | "find_prev" | "goto_line" => matches!(kind, Some(Text | Edit)),
        "edit_mode" | "undo" | "redo" => kind == Some(Text),
        "copy_right" | "copy_left" => matches!(kind, Some(Text | Folder)),
        "diffs_only" => matches!(kind, Some(Text | Table | Version | Media | Registry)),
        "next" | "prev" => matches!(kind, Some(Text | Hex | Table)),
        "swap" => matches!(kind, Some(Text | Folder | Hex | Image | Table | Sync | FolderMerge | Version | Media | Registry)),
        "reload" | "close_tab" => kind.is_some(),
        _ => true,
    }
}

impl App {
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.confirm.is_some() {
            return;
        }
        // while a text box has the keyboard, keys that move its caret stay with it
        let typing = ctx.egui_wants_keyboard_input();
        let mut hit = Vec::new();
        ctx.input_mut(|i| {
            for (mods, key, id, _) in SHORTCUTS {
                if typing && matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Z | Key::Y) {
                    continue;
                }
                if i.consume_shortcut(&KeyboardShortcut::new(mods, key)) {
                    hit.push(id);
                }
            }
        });
        for id in hit {
            self.run(ctx, id);
        }
    }

    pub(crate) fn run(&mut self, ctx: &egui::Context, id: &str) {
        if !applies(id, self.kind()) {
            return;
        }
        self.message.clear();
        if let Some(n) = command_name(id) {
            self.log(n);
        }
        match id {
            "new_text" => self.handle(Action::New(Kind::Text)),
            "new_folder" => self.handle(Action::New(Kind::Folder)),
            "new_hex" => self.handle(Action::New(Kind::Hex)),
            "new_image" => self.handle(Action::New(Kind::Image)),
            "new_merge" => self.handle(Action::New(Kind::Merge)),
            "new_table" => self.handle(Action::New(Kind::Table)),
            "new_edit" => self.handle(Action::New(Kind::Edit)),
            "new_sync" => self.handle(Action::New(Kind::Sync)),
            "new_foldermerge" => self.handle(Action::New(Kind::FolderMerge)),
            "new_version" => self.handle(Action::New(Kind::Version)),
            "new_media" => self.handle(Action::New(Kind::Media)),
            "new_registry" => self.handle(Action::New(Kind::Registry)),
            "open_files" => {
                if let Some(f) = rfd::FileDialog::new().set_title("Pick two files to compare").pick_files() {
                    self.take_paths(f.iter().map(|p| p.to_string_lossy().into_owned()).collect());
                }
            }
            "open_folders" => {
                if let Some(l) = rfd::FileDialog::new().set_title("Left folder").pick_folder() {
                    if let Some(r) = rfd::FileDialog::new().set_title("Right folder").pick_folder() {
                        self.open_auto(&l.to_string_lossy(), &r.to_string_lossy());
                    }
                }
            }
            "save_left" => self.command(Cmd::Save(false)),
            "save_right" => self.command(Cmd::Save(true)),
            "close_tab" => self.close_tab(self.active, false),
            "reopen" => {
                if let Some(r) = self.closed.pop() {
                    self.handle(Action::OpenRecent(r));
                }
            }
            "new_window" => {
                // the new window reads the settings from disk, so write the current ones first
                if self.persist {
                    self.settings.save();
                }
                if let Err(e) = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).spawn()) {
                    self.message = format!("Could not open a new window: {e}");
                }
            }
            "exit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            "copy_right" => self.command(Cmd::Copy(true)),
            "copy_left" => self.command(Cmd::Copy(false)),
            "swap" => self.command(Cmd::Swap),
            "edit_mode" => self.command(Cmd::EditMode),
            "diffs_only" => self.command(Cmd::DiffsOnly),
            "undo" => self.command(Cmd::Undo),
            "redo" => self.command(Cmd::Redo),
            "find" => self.command(Cmd::Find),
            "find_next" => self.command(Cmd::FindNext),
            "find_prev" => self.command(Cmd::FindPrev),
            "goto_line" => self.command(Cmd::GoToLine),
            "next" => self.command(Cmd::Next),
            "prev" => self.command(Cmd::Prev),
            "reload" => self.command(Cmd::Reload),
            "home" => self.active = 0,
            "sidebar" => self.settings.show_sidebar = !self.settings.show_sidebar,
            "info" => {
                // the information panel lives in the side bar
                self.settings.show_info = !(self.settings.show_info && self.settings.show_sidebar);
                self.settings.show_sidebar |= self.settings.show_info;
            }
            "line_numbers" => self.settings.show_line_numbers = !self.settings.show_line_numbers,
            "full_screen" => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
            }
            "theme_dark" => {
                self.settings.theme_mod.clear();
                self.settings.dark = true;
            }
            "theme_light" => {
                self.settings.theme_mod.clear();
                self.settings.dark = false;
            }
            "larger" => self.settings.font_size = (self.settings.font_size + 1.0).min(24.0),
            "smaller" => self.settings.font_size = (self.settings.font_size - 1.0).max(10.0),
            "text_reset" => self.settings.font_size = 14.0,
            "options" | "defaults" => self.show_settings = true,
            "log" => self.settings.show_log = !self.settings.show_log,
            "formats" => {
                self.options_page = "formats";
                self.show_settings = true;
            }
            "mods" => {
                self.options_page = "mods";
                self.show_settings = true;
            }
            "mods_reload" => self.reload_mods(),
            "about" => self.show_about = true,
            "update_auto" => {
                self.settings.check_updates = !self.settings.check_updates;
                if self.settings.check_updates && !self.update.checking() {
                    self.update = crate::update::start(ctx);
                }
            }
            "update_now" => {
                self.update = crate::update::start(ctx);
                self.update_manual = true;
                self.message = "Checking for updates…".into();
            }
            _ => {}
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let kind = self.kind();
        let s = self.settings.clone();
        let cmd = std::cell::Cell::new(None::<&'static str>);
        let mut open_recent = None;
        let mut demo = None;
        let mut new_tool: Option<Kind> = None;
        let mut mod_theme: Option<String> = None;
        let mut mod_cmd: Option<mods::CommandDef> = None;
        egui::MenuBar::new().ui(ui, |ui| {
            ui.spacing_mut().button_padding = Vec2::new(10.0, 4.0);
            let item = |ui: &mut egui::Ui, label: &str, id: &'static str| {
                let button = egui::Button::new(label).shortcut_text(keys_for(id));
                if ui.add_enabled(applies(id, kind), button).clicked() {
                    cmd.set(Some(id));
                    ui.close();
                }
            };
            // an on/off setting with a tick box
            let check = |ui: &mut egui::Ui, label: &str, on: bool, id: &'static str| {
                let mut v = on;
                if ui.add_enabled(applies(id, kind), egui::Checkbox::new(&mut v, label)).changed() {
                    cmd.set(Some(id));
                    ui.close();
                }
            };
            ui.menu_button("Session", |ui| {
                ui.set_min_width(MENU_W);
                ui.menu_button("New Session", |ui| {
                    for tool in crate::tools::TOOLS.iter() {
                        let label = if tool.kind.is_some() { tool.title.to_string() } else { format!("{} (planned)", tool.title) };
                        if ui.add_enabled(tool.kind.is_some(), egui::Button::new(label)).clicked() {
                            new_tool = tool.kind;
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Open Recent", |ui| {
                    if s.recent.is_empty() {
                        ui.label("Nothing yet");
                    }
                    for r in &s.recent {
                        let text = crate::home::label_for(r);
                        if ui.button(text).on_hover_text(format!("{}\n{}", r.left, r.right)).clicked() {
                            open_recent = Some(r.clone());
                            ui.close();
                        }
                    }
                });
                item(ui, "New Window", "new_window");
                item(ui, "Reopen Closed Tab", "reopen");
                ui.separator();
                item(ui, "Home", "home");
                item(ui, "Close Tab", "close_tab");
                ui.separator();
                item(ui, "Exit", "exit");
            });
            ui.menu_button("File", |ui| {
                ui.set_min_width(MENU_W);
                item(ui, "Open Files…", "open_files");
                item(ui, "Open Folders…", "open_folders");
                ui.separator();
                item(ui, "Save Left", "save_left");
                item(ui, "Save Right", "save_right");
                ui.separator();
                item(ui, "Reload from Disk", "reload");
            });
            if kind == Some(Kind::Folder) {
                ui.menu_button("Actions", |ui| {
                    ui.set_min_width(MENU_W);
                    item(ui, "Copy to Right", "copy_right");
                    item(ui, "Copy to Left", "copy_left");
                    ui.separator();
                    item(ui, "Swap Sides", "swap");
                    item(ui, "Refresh", "reload");
                });
            }
            ui.menu_button("Edit", |ui| {
                ui.set_min_width(MENU_W);
                item(ui, "Undo", "undo");
                item(ui, "Redo", "redo");
                ui.separator();
                item(ui, "Copy to Right", "copy_right");
                item(ui, "Copy to Left", "copy_left");
                ui.separator();
                item(ui, "Edit Text", "edit_mode");
                item(ui, "Swap Sides", "swap");
            });
            ui.menu_button("Search", |ui| {
                ui.set_min_width(MENU_W);
                item(ui, "Find…", "find");
                item(ui, "Find Next", "find_next");
                item(ui, "Find Previous", "find_prev");
                item(ui, "Go to Line…", "goto_line");
                ui.separator();
                item(ui, "Next Difference", "next");
                item(ui, "Previous Difference", "prev");
            });
            ui.menu_button("View", |ui| {
                ui.set_min_width(MENU_W);
                check(ui, "Side Bar", s.show_sidebar, "sidebar");
                check(ui, "Information Panel", s.show_info, "info");
                check(ui, "Line Numbers", s.show_line_numbers, "line_numbers");
                check(ui, "Log Pane", s.show_log, "log");
                item(ui, "Differences Only", "diffs_only");
                ui.separator();
                ui.menu_button("Theme", |ui| {
                    let built_in = s.theme_mod.is_empty();
                    if ui.radio(built_in && s.dark, "Dark").clicked() {
                        cmd.set(Some("theme_dark"));
                        ui.close();
                    }
                    if ui.radio(built_in && !s.dark, "Light").clicked() {
                        cmd.set(Some("theme_light"));
                        ui.close();
                    }
                    let extra = mods::themes();
                    if !extra.is_empty() {
                        ui.separator();
                        for th in extra {
                            if ui.radio(s.theme_mod == th.name, &th.name).clicked() {
                                mod_theme = Some(th.name.clone());
                                ui.close();
                            }
                        }
                    }
                });
                ui.menu_button("Text Size", |ui| {
                    item(ui, "Larger", "larger");
                    item(ui, "Smaller", "smaller");
                    item(ui, "Reset", "text_reset");
                });
                ui.separator();
                item(ui, "Full Screen", "full_screen");
            });
            ui.menu_button("Tools", |ui| {
                ui.set_min_width(MENU_W);
                item(ui, "Options…", "options");
                item(ui, "File Formats…", "formats");
                ui.separator();
                ui.menu_button("Try a Sample", |ui| {
                    for (k, label, _) in KINDS {
                        if ui.button(label).clicked() {
                            demo = Some(k);
                            ui.close();
                        }
                    }
                });
                check(ui, "Check for Updates Automatically", s.check_updates, "update_auto");
                ui.separator();
                ui.menu_button("Mods", |ui| {
                    item(ui, "Manage Mods…", "mods");
                    item(ui, "Reload Mods", "mods_reload");
                    let cmds = if s.allow_mod_programs { mods::commands() } else { Vec::new() };
                    if !cmds.is_empty() {
                        ui.separator();
                        for c in cmds {
                            let open = kind.is_some();
                            if ui.add_enabled(open, egui::Button::new(&c.title)).clicked() {
                                mod_cmd = Some(c);
                                ui.close();
                            }
                        }
                    }
                });
            });
            ui.menu_button("Help", |ui| {
                ui.set_min_width(MENU_W);
                item(ui, "Welcome & Shortcuts", "home");
                item(ui, "Check for Updates Now", "update_now");
                item(ui, "About Diffwright", "about");
            });
        });        if let Some(id) = cmd.get() {
            let ctx = ui.ctx().clone();
            self.run(&ctx, id);
        }
        if let Some(r) = open_recent {
            self.handle(Action::OpenRecent(r));
        }
        if let Some(name) = mod_theme {
            self.settings.theme_mod = name;
        }
        if let Some(c) = mod_cmd {
            self.run_mod_command(&c);
        }
        if let Some(k) = demo {
            self.handle(Action::Demo(k));
        }
        if let Some(k) = new_tool {
            self.handle(Action::New(k));
        }
    }

    fn rail(&mut self, ui: &mut egui::Ui) {
        let t = self.theme.clone();
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_space(6.0);
        let s = &self.settings;
        let buttons = [
            (Icon::Compare, "sidebar", "Side bar (Ctrl+B)", s.show_sidebar),
            (Icon::Info, "info", "Information panel", s.show_sidebar && s.show_info),
            (Icon::Home, "home", "Home", self.active == 0),
        ];
        for (icon, id, tip, on) in buttons {
            if chrome::rail_button(ui, &t, icon, tip, on) {
                self.run(&ctx, id);
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let t = self.theme.clone();
        let mut activate = None;
        let mut close = None;
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            if self.tabs.len() > 1 {
                chrome::heading(ui, "Open comparisons", &t);
                for (i, tab) in self.tabs.iter().enumerate().skip(1) {
                    let r = chrome::row(ui, &t, tab.body.kind(), &tab.title(), i == self.active, tab.body.unsaved());
                    if r.clicked() {
                        activate = Some(i);
                    }
                    if r.middle_clicked() {
                        close = Some(i);
                    }
                }
                ui.add_space(12.0);
            }
            chrome::heading(ui, "New comparison", &t);
            for (k, label, desc) in KINDS {
                if chrome::row(ui, &t, Some(k), label, false, false).on_hover_text(desc).clicked() {
                    open = Some(k);
                }
            }
            if self.settings.show_info {
                ui.add_space(12.0);
                chrome::heading(ui, "Information", &t);
                ui.spacing_mut().item_spacing.y = 2.0;
                let rows = self.tabs[self.active].body.info();
                if rows.is_empty() {
                    ui.label(RichText::new("Open a comparison to see its details.").size(12.0).color(t.chrome_text));
                }
                for (k, v) in rows {
                    ui.label(RichText::new(k).size(11.0).color(t.chrome_text));
                    ui.add(egui::Label::new(RichText::new(v).size(12.5).color(t.sidebar_text)).wrap());
                    ui.add_space(4.0);
                }
            }
        });
        if let Some(i) = activate {
            self.active = i;
        }
        if let Some(i) = close {
            self.close_tab(i, false);
        }
        if let Some(k) = open {
            self.handle(Action::New(k));
        }
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let t = self.theme.clone();
        let mut activate = None;
        let mut close = None;
        let mut new_tab = false;
        egui::ScrollArea::horizontal().id_salt("tabs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let hover = ui.input(|i| i.pointer.hover_pos());
                for (i, tab) in self.tabs.iter().enumerate() {
                    let active = i == self.active;
                    let mut label = tab.title();
                    if tab.body.unsaved() {
                        label.push_str(" *");
                    }
                    let font = FontId::proportional(13.0);
                    let text_w = ui.painter().layout_no_wrap(label.clone(), font.clone(), Color32::WHITE).size().x;
                    let size = Vec2::new((text_w + 78.0).max(130.0), chrome::TAB_H);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let p = ui.painter();
                    let fill = if active {
                        t.tab_active
                    } else if resp.hovered() {
                        t.line_highlight
                    } else {
                        t.chrome
                    };
                    p.rect_filled(rect, 0.0, fill);
                    if active {
                        p.rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 2.0), rect.max), 0.0, t.accent);
                    }
                    let color = if active { t.foreground } else { t.chrome_text };
                    chrome::badge(p, egui::pos2(rect.left() + 12.0, rect.center().y), tab.body.kind());
                    p.text(egui::pos2(rect.left() + 44.0, rect.center().y), Align2::LEFT_CENTER, &label, font, color);
                    // the Home tab stays
                    let close_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(16.0));
                    let over_close = i != 0 && hover.is_some_and(|h| close_rect.contains(h));
                    if i != 0 && (resp.hovered() || active) {
                        if over_close {
                            p.rect_filled(close_rect, 3.0, t.popup_selected);
                        }
                        let c = close_rect.center();
                        let s = 3.5;
                        let st = egui::Stroke::new(1.3_f32, color);
                        p.line_segment([c + Vec2::new(-s, -s), c + Vec2::new(s, s)], st);
                        p.line_segment([c + Vec2::new(-s, s), c + Vec2::new(s, -s)], st);
                    }
                    if resp.clicked() {
                        if over_close {
                            close = Some(i);
                        } else {
                            activate = Some(i);
                        }
                    }
                    if resp.middle_clicked() && i != 0 {
                        close = Some(i);
                    }
                }
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(chrome::TAB_H), Sense::click());
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(18.0), t.chrome_text);
                if resp.on_hover_text("New text compare (Ctrl+N)").clicked() {
                    new_tab = true;
                }
            });
        });
        if let Some(i) = activate {
            self.active = i;
        }
        if let Some(i) = close {
            self.close_tab(i, false);
        }
        if new_tab {
            self.handle(Action::New(Kind::Text));
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let t = self.theme.clone();
        let mut cells = self.tabs[self.active].body.status_cells();
        if !self.message.is_empty() {
            cells = vec![self.message.clone()];
        }
        let kind = self.kind();
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            for (i, c) in cells.iter().enumerate() {
                if i > 0 {
                    ui.separator();
                }
                if i == 0 && c.contains("difference section") {
                    ui.label(RichText::new("≠").size(13.0).strong().color(Color32::from_rgb(224, 72, 72)));
                }
                let w = if i == 0 { 190.0 } else { 0.0 };
                ui.add_sized([w, 16.0], egui::Label::new(RichText::new(c).size(12.0).color(t.chrome_text)).selectable(false));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = KINDS.iter().find(|k| Some(k.0) == kind).map(|k| k.1).unwrap_or("Home");
                chrome::pill(ui, name, t.popup_selected, t.foreground);
                ui.add_space(8.0);
                let theme = if t.dark { "Dark" } else { "Light" };
                if chrome::pill(ui, theme, t.popup_selected, t.foreground).on_hover_text("Switch theme").clicked() {
                    self.run(&ctx, if t.dark { "theme_light" } else { "theme_dark" });
                }
                if let Some(r) = self.update.available().cloned() {
                    ui.add_space(8.0);
                    if chrome::pill(ui, &format!("Update {}", r.version), t.accent, t.foreground).on_hover_text("A newer version is available: open its page").clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(r.url));
                    }
                }
            });
        });
    }

    /// The running log under folder comparisons: what was opened and what was done.
    fn log_pane(&mut self, ui: &mut egui::Ui) {
        let color = self.theme.chrome_text;
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for line in &self.log {
                ui.label(RichText::new(line).size(12.0).color(color));
            }
        });
    }

    fn confirm_ui(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.confirm else { return };
        let mut go = false;
        let mut cancel = ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.label(match pending {
                Some(_) => "This tab has unsaved changes or a sync still running. Close it anyway?",
                None => "Some tabs have unsaved changes or a sync still running. Exit anyway?",
            });
            ui.horizontal(|ui| {
                go = ui.button("Discard changes").clicked();
                cancel |= ui.button("Keep editing").clicked();
            });
        });
        if go {
            self.confirm = None;
            match pending {
                Some(id) => {
                    if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                        self.close_tab(i, true);
                    }
                }
                None => {
                    self.quit_anyway = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        } else if cancel {
            self.confirm = None;
        }
    }

    /// Draws everything around the comparison, then the comparison itself.
    pub(crate) fn draw_panels(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let t = self.theme.clone();
        let ctx = ui.ctx().clone();
        let fill = |c: Color32, x: i8, y: i8| egui::Frame::default().fill(c).inner_margin(egui::Margin::symmetric(x, y));
        Panel::top("menu").frame(fill(t.chrome, 6, 2)).show(ui, |ui| self.menu_bar(ui));
        Panel::bottom("status").frame(fill(t.chrome, 10, 4)).show(ui, |ui| self.status_bar(ui));
        if self.kind() == Some(Kind::Folder) && self.settings.show_log {
            Panel::bottom("log").resizable(true).default_size(86.0).size_range(40.0..=320.0).frame(fill(t.chrome, 8, 2)).show(ui, |ui| self.log_pane(ui));
        }
        Panel::left("rail").exact_size(chrome::RAIL_W).resizable(false).frame(fill(t.rail, 0, 0)).show_separator_line(false).show(ui, |ui| self.rail(ui));
        if self.settings.show_sidebar && self.active != 0 {
            Panel::left("sidebar").resizable(true).default_size(240.0).size_range(180.0..=460.0).frame(fill(t.sidebar, 8, 4)).show_separator_line(false).show(ui, |ui| self.sidebar(ui));
        }
        Panel::top("tabs").frame(fill(t.chrome, 0, 0)).show_separator_line(false).show(ui, |ui| self.tab_bar(ui));
        egui::CentralPanel::default().frame(fill(t.background, 8, 4)).show(ui, |ui| self.body_ui(ui, actions));
        self.about_ui(&ctx);
        self.options_window(&ctx);
        self.confirm_ui(&ctx);
    }
}

/// A friendly line for the log when a command is run.
fn command_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "copy_right" => "Copy to right",
        "copy_left" => "Copy to left",
        "swap" => "Swap sides",
        "reload" => "Refresh",
        "save_left" => "Save left",
        "save_right" => "Save right",
        _ => return None,
    })
}