//! The Options window: general settings, then one page for each tool.
//!
//! Pages for tools that are not built yet say so, so the list already shows everything the program will offer
//! and the settings each one gets have somewhere to go.

use crate::tools::{self, TOOLS};
use crate::{foldercmp, mods, App};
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
                    page_button(ui, &mut self.options_page, "formats", "File Formats");
                    page_button(ui, &mut self.options_page, "confirm", "Confirmations");
                    page_button(ui, &mut self.options_page, "backups", "Backups");
                    page_button(ui, &mut self.options_page, "keys", "Shortcuts");
                    page_button(ui, &mut self.options_page, "colors", "Colors");
                    page_button(ui, &mut self.options_page, "mods", "Mods");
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

    fn mods_page(&mut self, ui: &mut egui::Ui) {
        let muted = self.theme.chrome_text;
        ui.label(RichText::new("Mods").strong());
        ui.label(
            RichText::new("A mod is a small JSON file in the mods folder. It can map file types to a tool and a syntax colouring, add colour themes, and add menu commands.")
                .color(muted),
        );
        let dir = mods::dir();
        ui.horizontal(|ui| {
            if ui.add_enabled(dir.is_some(), egui::Button::new("Open the mods folder")).clicked() {
                if let Some(d) = &dir {
                    match mods::write_example(d) {
                        Ok(_) => mods::open_folder(d),
                        Err(e) => self.message = format!("Could not create the mods folder: {e}"),
                    }
                }
            }
            if ui.button("Reload").clicked() {
                self.reload_mods();
            }
        });
        if let Some(d) = &dir {
            ui.label(RichText::new(d.display().to_string()).size(11.5).color(muted));
        }
        ui.separator();
        let list = mods::list();
        if list.is_empty() {
            ui.label("No mods yet. \"Open the mods folder\" creates it with an example mod to copy.");
        }
        let mut changed = false;
        for (file, name, what, on, err) in &list {
            ui.horizontal_wrapped(|ui| {
                let mut v = *on;
                if ui.add_enabled(err.is_none(), egui::Checkbox::new(&mut v, name)).changed() {
                    let dis = &mut self.settings.mods_disabled;
                    dis.retain(|f| f != file);
                    if !v {
                        dis.push(file.clone());
                    }
                    changed = true;
                }
                match err {
                    Some(e) => ui.label(RichText::new(format!("{file}: {e}")).color(self.theme.warm)),
                    None => ui.label(RichText::new(format!("{file} — {what}")).size(11.5).color(muted)),
                };
            });
        }
        if changed {
            mods::set_disabled(&self.settings.mods_disabled);
            if !mods::themes().iter().any(|t| t.name == self.settings.theme_mod) {
                self.settings.theme_mod.clear();
            }
        }
        ui.separator();
        ui.label(RichText::new("Programs").strong());
        ui.checkbox(&mut self.settings.allow_mod_programs, "Allow mods to start programs");
        ui.label(
            RichText::new("Off by default. When on, a mod's commands appear under Tools > Mods and start the program it names with the two open files. Turn this on only for mods you trust.")
                .size(11.5)
                .color(muted),
        );
    }

    fn formats_page(&mut self, ui: &mut egui::Ui) {
        let muted = self.theme.chrome_text;
        ui.label(RichText::new("File Formats").strong());
        ui.label(RichText::new("Choose how files of a type open. The first row that lists an extension wins, over mods and the built-in choice. Changes apply to comparisons opened or reloaded from now on.").color(muted));
        ui.add_space(6.0);
        const TOOLS: [(&str, &str); 8] = [("", "Automatic"), ("text", "Text"), ("table", "Table"), ("hex", "Hex"), ("image", "Picture"), ("version", "Version"), ("media", "Media"), ("registry", "Registry")];
        const SYNTAX: [(&str, &str); 7] = [("", "Automatic"), ("plain", "Plain text"), ("rust", "Rust"), ("c-like", "C-like"), ("python", "Python"), ("script", "Script"), ("json", "JSON")];
        let combo = |ui: &mut egui::Ui, id: (&str, usize), value: &mut String, choices: &[(&str, &str)]| {
            let shown = choices.iter().find(|c| c.0 == value.as_str()).map_or(value.as_str(), |c| c.1).to_string();
            egui::ComboBox::from_id_salt(id).selected_text(shown).width(100.0).show_ui(ui, |ui| {
                for (key, label) in choices {
                    ui.selectable_value(value, key.to_string(), *label);
                }
            });
        };
        let before = self.settings.formats.clone();
        let mut remove = None;
        egui::Grid::new("formats").num_columns(5).spacing([10.0, 6.0]).show(ui, |ui| {
            for title in ["Extensions", "Opens in", "Syntax", "Tab width", ""] {
                ui.label(RichText::new(title).size(11.5).color(muted));
            }
            ui.end_row();
            for (i, f) in self.settings.formats.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut f.extensions).desired_width(150.0).hint_text("cs, csproj"));
                combo(ui, ("tool", i), &mut f.tool, &TOOLS);
                combo(ui, ("syntax", i), &mut f.syntax, &SYNTAX);
                let mut tab = if f.tab_width == 0 { crate::formats::DEFAULT_TAB } else { f.tab_width };
                if ui.add(egui::DragValue::new(&mut tab).range(1..=16)).changed() {
                    f.tab_width = tab;
                }
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            self.settings.formats.remove(i);
        }
        if ui.button("Add a format").clicked() {
            self.settings.formats.push(Default::default());
        }
        if self.settings.formats != before {
            crate::formats::set(&self.settings.formats);
        }
    }

    fn settings_file_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings file").strong());
        let dialog = || rfd::FileDialog::new().add_filter("Diffwright settings", &["json"]);
        let armed = ui.scope_id().with("restore_armed");
        let now = ui.input(|i| i.time);
        let sure = ui.data(|d| d.get_temp::<f64>(armed)).is_some_and(|t| now - t < 5.0);
        if sure {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        ui.horizontal(|ui| {
            if ui.button("Export…").clicked() {
                if let Some(p) = dialog().set_file_name("diffwright-settings.json").save_file() {
                    self.message = match self.settings.export_to(&p) {
                        Ok(()) => "Settings exported".into(),
                        Err(e) => format!("Could not export: {e}"),
                    };
                }
            }
            if ui.button("Import…").clicked() {
                if let Some(p) = dialog().pick_file() {
                    match self.settings.import_from(&p) {
                        Ok(s) => {
                            self.replace_settings(s);
                            self.message = "Settings imported".into();
                        }
                        Err(e) => self.message = format!("Could not import: {e}"),
                    }
                }
            }
            let label = if sure { "Click again to restore defaults" } else { "Restore defaults" };
            if ui.button(label).on_hover_text("Saved sessions and the list of opened files are kept").clicked() {
                if sure {
                    let s = self.settings.restored();
                    self.replace_settings(s);
                    self.message = "Default settings restored".into();
                }
                ui.data_mut(|d| d.insert_temp(armed, if sure { f64::MIN } else { now }));
            }
        });
    }

    fn confirm_page(&mut self, ui: &mut egui::Ui) {
        let muted = self.theme.chrome_text;
        ui.label(RichText::new("Confirmations").strong());
        ui.label(RichText::new("Ask before:").color(muted));
        let c = &mut self.settings.confirm;
        ui.checkbox(&mut c.delete, "Deleting from a folder comparison");
        ui.checkbox(&mut c.overwrite, "Copying over something that exists, in a folder comparison");
        ui.checkbox(&mut c.sync, "Running a folder sync");
        ui.checkbox(&mut c.merge, "Writing a folder merge");
        ui.checkbox(&mut c.forget, "Forgetting saved sessions");
        ui.separator();
        ui.label(RichText::new("These always ask, as work would be lost: closing with unsaved changes, saving over a file that changed on disk, a sync that deletes with backups off, and a merge that leaves conflicts out.").size(11.5).color(muted));
    }

    fn backups_page(&mut self, ui: &mut egui::Ui) {
        let muted = self.theme.chrome_text;
        ui.label(RichText::new("Backups").strong());
        ui.label(RichText::new("Keep a copy first of:").color(muted));
        let b = &mut self.settings.backups;
        ui.checkbox(&mut b.saves, "A file saved over by Text Compare, Text Edit or Text Merge");
        ui.checkbox(&mut b.folders, "Anything Folder Compare copies over or deletes");
        ui.checkbox(&mut b.sync, "Anything a folder sync replaces or deletes (how a new sync starts out)");
        ui.separator();
        ui.label(RichText::new("Backup folder").strong());
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut b.dir).hint_text("In the Diffwright settings folder").desired_width(300.0));
            if ui.button("Choose…").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    b.dir = p.display().to_string();
                }
            }
            if ui.add_enabled(!b.dir.is_empty(), egui::Button::new("Use default")).clicked() {
                b.dir.clear();
            }
        });
        match crate::backup::root(&b.dir) {
            Some(p) => ui.label(RichText::new(format!("Copies go to {}", p.display())).size(11.5).color(muted)),
            None => ui.label(RichText::new("Type a full path. Until then, anything that needs a backup is left unchanged.").size(11.5).color(self.theme.warm)),
        };
        ui.label(RichText::new("Copies are never removed by Diffwright, so clear the folder out now and then.").size(11.5).color(muted));
    }

    /// The next key press while a shortcut is being set.
    fn capture_key(&mut self, ui: &egui::Ui) {
        let Some(id) = self.capturing else { return };
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*modifiers, *key)),
                _ => None,
            })
        });
        let Some((mods, key)) = pressed else { return };
        if key == egui::Key::Escape {
            self.capturing = None;
            self.keys_note.clear();
            return;
        }
        if let Some(why) = crate::keys::refused(mods, key) {
            self.keys_note = why.into();
            return;
        }
        let chord = crate::keys::format(mods, key);
        match crate::keys::used_by(&chord, &self.settings.keys, id) {
            Some(other) => self.keys_note = format!("{chord} is already used by “{other}”. Clear it there first, or press something else."),
            None => {
                self.settings.keys.insert(id.into(), chord);
                self.capturing = None;
                self.keys_note.clear();
            }
        }
    }

    fn keys_page(&mut self, ui: &mut egui::Ui) {
        use crate::keys;
        self.capture_key(ui);
        let muted = self.theme.chrome_text;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Shortcuts").strong());
            if ui.add_enabled(!self.settings.keys.is_empty(), egui::Button::new("Restore all")).clicked() {
                self.settings.keys.clear();
                self.capturing = None;
                self.keys_note.clear();
            }
        });
        if self.keys_note.is_empty() {
            let hint = if self.capturing.is_some() { "Press the new keys, or Escape to leave it as it is." } else { "Choose Change, then press the keys." };
            ui.label(RichText::new(hint).size(11.5).color(muted));
        } else {
            ui.label(RichText::new(&self.keys_note).size(11.5).color(self.theme.warm));
        }
        egui::ScrollArea::vertical().max_height(430.0).auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("key_list").num_columns(5).striped(true).show(ui, |ui| {
                for (id, name, _) in keys::COMMANDS {
                    let now = keys::chords(id, &self.settings.keys).join(", ");
                    ui.label(*name);
                    if self.capturing == Some(*id) {
                        ui.label(RichText::new("Press keys…").color(self.theme.accent));
                    } else {
                        ui.label(if now.is_empty() { RichText::new("none").color(muted) } else { RichText::new(&now).monospace() });
                    }
                    if ui.button("Change").clicked() {
                        self.capturing = Some(*id);
                        self.keys_note.clear();
                    }
                    if ui.add_enabled(!now.is_empty(), egui::Button::new("Clear")).clicked() {
                        self.settings.keys.insert((*id).into(), String::new());
                        self.capturing = None;
                        self.keys_note.clear();
                    }
                    if ui.add_enabled(self.settings.keys.contains_key(*id), egui::Button::new("Default")).clicked() {
                        let mut without = self.settings.keys.clone();
                        without.remove(*id);
                        let taken = keys::chords(id, &without).into_iter().find_map(|c| keys::used_by(&c, &without, id).map(|o| (c, o)));
                        self.capturing = None;
                        match taken {
                            Some((chord, other)) => self.keys_note = format!("Its default, {chord}, is now used by “{other}”. Clear it there first."),
                            None => {
                                self.settings.keys = without;
                                self.keys_note.clear();
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        });
    }

    fn colors_page(&mut self, ui: &mut egui::Ui) {
        use crate::colors;
        let muted = self.theme.chrome_text;
        let dark = self.settings.dark;
        let mod_theme = self.settings.theme_mod.clone();
        ui.label(RichText::new("Colors").strong());
        ui.horizontal(|ui| {
            ui.label("Editing:");
            for (label, to_dark) in [("Dark", true), ("Light", false)] {
                if ui.radio(mod_theme.is_empty() && dark == to_dark, label).clicked() {
                    self.settings.theme_mod.clear();
                    self.settings.dark = to_dark;
                }
            }
            let prefix = colors::full_key(dark, "");
            let changed = self.settings.colors.keys().any(|k| k.starts_with(&prefix));
            if ui.add_enabled(changed, egui::Button::new("Restore this theme")).clicked() {
                self.settings.colors.retain(|k, _| !k.starts_with(&prefix));
            }
        });
        let custom = &mut self.settings.colors;
        let mut pal = colors::palette(dark, custom);
        let mut theme = colors::theme(dark, custom);
        let mut row = |ui: &mut egui::Ui, key: &str, name: &str, colour: &mut egui::Color32| {
            let full = colors::full_key(dark, key);
            ui.label(name);
            let mut rgb = [colour.r(), colour.g(), colour.b()];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                custom.insert(full.clone(), colors::to_hex(egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])));
            }
            if ui.add_enabled(custom.contains_key(&full), egui::Button::new("Default")).clicked() {
                custom.remove(&full);
            }
            ui.end_row();
        };
        egui::ScrollArea::vertical().max_height(430.0).auto_shrink(false).show(ui, |ui| {
            ui.label(RichText::new("Comparisons").color(muted));
            egui::Grid::new("comparison_colors").num_columns(3).show(ui, |ui| {
                for (key, name) in colors::COMPARISON {
                    if let Some(c) = colors::palette_field(&mut pal, key) {
                        row(ui, key, name, c);
                    }
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Interface").color(muted));
            if mod_theme.is_empty() {
                egui::Grid::new("interface_colors").num_columns(3).show(ui, |ui| {
                    for (key, name) in colors::INTERFACE {
                        if let Some(c) = colors::theme_field(&mut theme, key) {
                            row(ui, key, name, c);
                        }
                    }
                });
            } else {
                ui.label(format!("The mod theme “{mod_theme}” sets these. Choose Dark or Light above to change them."));
            }
        });
    }

    fn replace_settings(&mut self, settings: crate::settings::Settings) {
        self.settings = settings;
        self.home_sel = None;
        crate::formats::set(&self.settings.formats);
        if self.persist {
            self.reload_mods();
        }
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
                    let armed = ui.scope_id().with("forget_armed");
                    let now = ui.input(|i| i.time);
                    let sure = ui.data(|d| d.get_temp::<f64>(armed)).is_some_and(|t| now - t < 5.0);
                    if sure {
                        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                    }
                    if ui.button(if sure { "Click again to forget them" } else { "Forget saved sessions" }).clicked() {
                        if sure || !self.settings.confirm.forget {
                            self.settings.sessions.clear();
                            self.home_sel = None;
                            ui.data_mut(|d| d.remove_temp::<f64>(armed));
                        } else {
                            ui.data_mut(|d| d.insert_temp(armed, now));
                        }
                    }
                });
                ui.separator();
                self.settings_file_ui(ui);
                ui.separator();
                ui.label(RichText::new("Updates").strong());
                let mut on = self.settings.check_updates;
                if ui.checkbox(&mut on, "Check for a newer version when the program starts").on_hover_text("Off by default. Sends one request to GitHub with only the program name and version.").changed() {
                    self.run(ctx, "update_auto");
                }
            }
            "mods" => self.mods_page(ui),
            "formats" => self.formats_page(ui),
            "confirm" => self.confirm_page(ui),
            "backups" => self.backups_page(ui),
            "keys" => self.keys_page(ui),
            "colors" => self.colors_page(ui),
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
                ui.label(RichText::new("Editing").strong());
                ui.checkbox(&mut self.settings.auto_indent, "Indent a new line like the line above");
                ui.checkbox(&mut self.settings.filtered_counts, "Show how many lines a filtered view hides");
                ui.separator();
                ui.label(RichText::new("Appearance of new comparisons").strong());
                ui.checkbox(&mut self.settings.syntax_default, "Colour keywords, strings and comments");
                ui.checkbox(&mut self.settings.show_ws_default, "Show spaces and tabs as marks");
            }
            "table" => {
                ui.label(RichText::new("New table comparisons").strong());
                ui.checkbox(&mut self.settings.table.header, "The first row names the columns");
                ui.checkbox(&mut self.settings.table.trim, "Ignore spaces around values");
                ui.checkbox(&mut self.settings.table.ignore_case, "Ignore upper and lower case");
                ui.checkbox(&mut self.settings.table.numeric, "Compare numbers as numbers (1 and 1.0 match)");
                ui.separator();
                ui.checkbox(&mut self.settings.table_for_csv, "Open .csv, .tsv, .tab and .psv files in Table Compare")
                    .on_hover_text("Off: they open in Text Compare. A mod can still choose a tool for a file type.");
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
