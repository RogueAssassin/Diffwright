//! Text Edit: one text file, with the same colours and search as Text Compare.
//!
//! The file is saved the way it was read: the byte order mark and Windows line ends are kept, and a file that
//! is not UTF-8 is shown but never written back.

use crate::syntax::{self, Lang};
use crate::{chrome, util, Action, Cmd, Env, Info};
use eframe::egui::text::{CCursor, CCursorRange, LayoutJob};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{self, Align, Align2, Color32, FontId, Key, Pos2, Rect, ScrollArea, TextBuffer, TextEdit, Vec2};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::SystemTime;

/// Larger files are refused: the editor lays the whole text out at once.
const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Above this size the text is shown without syntax colours.
const MAX_COLOURED: usize = 200 * 1024;

#[derive(Default)]
pub struct TextEditTab {
    /// What is typed in the path box.
    path: String,
    /// The file that was loaded, which Save writes to.
    pub file: String,
    text: String,
    saved: String,
    bom: bool,
    crlf: bool,
    /// Shown but not editable: not UTF-8.
    read_only: bool,
    mtime: Option<SystemTime>,
    lang: Option<Lang>,
    status: String,
    find_open: bool,
    find_focus: bool,
    find: String,
    case: bool,
    /// Matches as character positions.
    matches: Vec<usize>,
    current: usize,
    matched_for: u64,
    goto_open: bool,
    goto_focus: bool,
    goto: String,
    /// A character to bring into view on the next frame.
    reveal: Option<usize>,
    cursor: usize,
    reload_armed: bool,
    overwrite_armed: bool,
    keep: crate::settings::Backups,
    /// The editing box, once shown: its undo history is kept under this.
    editor_id: Option<egui::Id>,
    /// Files loaded so far: each gets an editing box, and so an undo history, of its own.
    loads: u64,
    pending: Vec<Cmd>,
    cache: Option<(u64, LayoutJob)>,
}

pub(crate) fn modified_at(path: &str) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Line ends are Windows ones only when every line end is, so a mixed file is left exactly as it is.
fn is_crlf(text: &str) -> bool {
    let all = text.matches('\n').count();
    all > 0 && text.matches("\r\n").count() == all
}

/// After Enter has put the caret at `at` (a character position), repeats the indent of the line above.
/// Returns where the caret goes, or `None` when nothing was added.
fn indent_new_line(text: &mut String, at: usize) -> Option<usize> {
    let byte = text.char_indices().nth(at).map_or(text.len(), |c| c.0);
    let above = text[..byte].strip_suffix('\n')?;
    let line = &above[above.rfind('\n').map_or(0, |i| i + 1)..];
    let indent: String = line.chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
    if indent.is_empty() {
        return None;
    }
    text.insert_str(byte, &indent);
    Some(at + indent.len())
}

/// Character positions where `needle` starts in `text`.
fn find_all(text: &str, needle: &str, case: bool) -> Vec<usize> {
    let fold = |c: char| if case { c } else { c.to_lowercase().next().unwrap_or(c) };
    let n: Vec<char> = needle.chars().map(fold).collect();
    if n.is_empty() {
        return Vec::new();
    }
    let h: Vec<char> = text.chars().map(fold).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n.len() <= h.len() {
        if h[i..i + n.len()] == n[..] {
            out.push(i);
            i += n.len();
        } else {
            i += 1;
        }
    }
    out
}

/// The character position where a line (counted from 1) starts; past the end gives the last line.
fn line_start(text: &str, line: usize) -> usize {
    let (mut at, mut seen, mut last) = (0, 1, 0);
    for c in text.chars() {
        if seen >= line {
            break;
        }
        at += 1;
        if c == '\n' {
            seen += 1;
            last = at;
        }
    }
    if seen >= line { at } else { last }
}

/// Line and column, both from 1, of a character position.
fn line_col(text: &str, at: usize) -> (usize, usize) {
    text.chars().take(at).fold((1, 1), |(l, c), ch| if ch == '\n' { (l + 1, 1) } else { (l, c + 1) })
}

struct Paint<'a> {
    lang: Lang,
    dark: bool,
    font: FontId,
    color: Color32,
    matches: &'a [usize],
    len: usize,
    current: Option<usize>,
    mark: Color32,
}

fn layout(text: &str, p: &Paint) -> LayoutJob {
    let mut job = LayoutJob::default();
    let coloured = p.lang != Lang::Plain && text.len() <= MAX_COLOURED;
    let lines: Vec<String> = if coloured { text.split('\n').map(str::to_string).collect() } else { Vec::new() };
    let blocks = if coloured { syntax::block_states(p.lang, &lines) } else { Vec::new() };
    let mut at = 0;
    let mut next_match = 0;
    for (li, line) in text.split_inclusive('\n').enumerate() {
        let spans = if coloured {
            let bare = line.strip_suffix('\n').unwrap_or(line);
            syntax::spans(p.lang, bare, blocks.get(li).copied().unwrap_or(false)).0
        } else {
            Vec::new()
        };
        let mut run = String::new();
        let mut style = (p.color, Color32::TRANSPARENT, false);
        let mut push = |run: &mut String, style: (Color32, Color32, bool)| {
            if !run.is_empty() {
                let mut font_id = p.font.clone();
                if style.2 {
                    font_id.family = crate::theme::bold_mono();
                }
                job.append(run, 0.0, egui::TextFormat { font_id, color: style.0, background: style.1, ..Default::default() });
                run.clear();
            }
        };
        for (ci, ch) in line.chars().enumerate() {
            let token = spans.iter().find(|(r, _)| r.contains(&ci)).map(|(_, t)| *t);
            let fg = token.and_then(|t| syntax::color(t, p.dark)).unwrap_or(p.color);
            let bold = token.is_some_and(syntax::bold);
            while p.matches.get(next_match).is_some_and(|m| m + p.len <= at) {
                next_match += 1;
            }
            let bg = match p.matches.get(next_match) {
                Some(&m) if m <= at => {
                    if p.current == Some(next_match) { p.mark } else { p.mark.gamma_multiply(0.45) }
                }
                _ => Color32::TRANSPARENT,
            };
            if (fg, bg, bold) != style {
                push(&mut run, style);
                style = (fg, bg, bold);
            }
            run.push(ch);
            at += 1;
        }
        push(&mut run, style);
    }
    job
}

impl TextEditTab {
    pub fn new(path: &str) -> Self {
        let mut t = Self { path: path.into(), ..Default::default() };
        t.load();
        t
    }

    pub fn from_text(text: &str) -> Self {
        Self { text: text.into(), saved: text.into(), lang: Some(Lang::Rust), ..Default::default() }
    }

    pub fn title(&self) -> String {
        let name = if self.file.is_empty() { "Untitled".into() } else { util::file_name(&self.file) };
        name.to_string()
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }

    fn lang(&self) -> Lang {
        self.lang.unwrap_or(Lang::Plain)
    }

    fn load(&mut self) {
        self.status.clear();
        self.reload_armed = false;
        self.overwrite_armed = false;
        let path = self.path.trim().to_string();
        if path.is_empty() {
            return;
        }
        let refuse = match std::fs::metadata(&path) {
            Ok(m) if m.is_dir() => Some("That is a folder".to_string()),
            Ok(m) if m.len() > MAX_BYTES => Some(format!("Too large to edit here (over {})", util::human_size(MAX_BYTES))),
            Ok(_) if util::looks_binary(Path::new(&path)) => Some("This looks like a binary file: open it in Hex Compare".to_string()),
            _ => None,
        };
        if let Some(why) = refuse {
            self.status = why;
            return;
        }
        let read = if Path::new(&path).exists() {
            util::read_text_file(&path)
        } else {
            self.status = "New file: it is created when you save".into();
            Ok(util::TextFile::default())
        };
        match read {
            Ok(f) => {
                self.crlf = is_crlf(&f.text);
                self.text = if self.crlf { f.text.replace("\r\n", "\n") } else { f.text };
                self.saved = self.text.clone();
                self.bom = f.bom;
                self.read_only = f.lossy;
                if f.lossy {
                    self.status = "Not UTF-8 text: it can be viewed but not saved".into();
                }
                self.mtime = modified_at(&path);
                self.lang = Some(Lang::for_path(&path));
                self.file = path;
                self.matched_for = 0;
                self.cursor = 0;
                self.loads += 1;
                self.editor_id = None;
            }
            Err(e) => self.status = e,
        }
    }

    /// Loading over unsaved changes takes a second request.
    fn request_load(&mut self) {
        if self.dirty() && !self.reload_armed {
            self.reload_armed = true;
            self.status = "Unsaved changes: do that again to discard them".into();
            return;
        }
        self.load();
    }

    fn bytes_to_write(&self) -> String {
        if self.crlf { self.text.replace("\r\n", "\n").replace('\n', "\r\n") } else { self.text.clone() }
    }

    fn save(&mut self) {
        if self.read_only {
            self.status = "Not saved: the file is not UTF-8 text".into();
            return;
        }
        if self.file.is_empty() {
            self.save_as();
            return;
        }
        if modified_at(&self.file) != self.mtime && !self.overwrite_armed {
            self.overwrite_armed = true;
            self.status = "The file changed on disk since it was opened: save again to overwrite it".into();
            return;
        }
        if let Err(e) = crate::backup::before(std::path::Path::new(&self.file), self.keep.saves, &self.keep.dir) {
            self.status = format!("Not saved: {e}");
            return;
        }
        match util::write_text_file(&self.file, &self.bytes_to_write(), self.bom) {
            Ok(()) => {
                self.saved = self.text.clone();
                self.mtime = modified_at(&self.file);
                self.overwrite_armed = false;
                self.status = format!("Saved {}", util::file_name(&self.file));
            }
            Err(e) => self.status = format!("Could not save: {e}"),
        }
    }

    fn save_as(&mut self) {
        if self.read_only {
            self.status = "Not saved: the file is not UTF-8 text".into();
            return;
        }
        let Some(p) = rfd::FileDialog::new().save_file() else { return };
        self.file = p.to_string_lossy().into_owned();
        self.path = self.file.clone();
        // the dialog has already asked about replacing an existing file
        self.mtime = modified_at(&self.file);
        self.lang = Some(Lang::for_path(&self.file));
        self.save();
    }

    /// Steps the editing box's own history, for the menu and for keys chosen in Options.
    fn history(&mut self, ctx: &egui::Context, redo: bool) {
        if self.read_only {
            return;
        }
        let Some(id) = self.editor_id else { return };
        let Some(mut state) = TextEditState::load(ctx, id) else { return };
        let mut undoer = state.undoer();
        let now = (state.cursor.char_range().unwrap_or_default(), self.text.clone());
        let step = if redo { undoer.redo(&now) } else { undoer.undo(&now) };
        if let Some((range, text)) = step.cloned() {
            self.text = text;
            state.cursor.set_char_range(Some(range));
            state.set_undoer(undoer);
            state.store(ctx, id);
        }
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    fn update_matches(&mut self) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&self.text, &self.find, self.case, self.find_open).hash(&mut h);
        let key = h.finish();
        if key != self.matched_for {
            self.matched_for = key;
            self.matches = if self.find_open { find_all(&self.text, &self.find, self.case) } else { Vec::new() };
            self.current = self.matches.iter().position(|&m| m >= self.cursor).unwrap_or(0);
        }
    }

    fn step(&mut self, forward: bool) {
        self.update_matches();
        let n = self.matches.len();
        if n == 0 {
            return;
        }
        self.current = if forward { (self.current + 1) % n } else { (self.current + n - 1) % n };
        self.reveal = Some(self.matches[self.current]);
    }

    pub fn info(&self) -> Info {
        vec![
            ("File", if self.file.is_empty() { "Not saved yet".into() } else { self.file.clone() }),
            ("Lines", self.text.split('\n').count().to_string()),
            ("Characters", self.text.chars().count().to_string()),
            ("Syntax", self.lang().name().to_string()),
            ("Encoding", if self.read_only { "Not UTF-8".into() } else if self.bom { "UTF-8 BOM".into() } else { "UTF-8".into() }),
            ("Line ends", if self.crlf { "Windows (CRLF)".into() } else { "Unix or mixed".into() }),
        ]
    }

    pub fn status_cells(&self) -> Vec<String> {
        let (line, col) = line_col(&self.text, self.cursor);
        let mut cells = vec![if self.dirty() { "Modified" } else { "Saved" }.to_string(), format!("Line {line}, column {col}")];
        if !self.status.is_empty() {
            cells.push(self.status.clone());
        }
        cells
    }

    pub fn status_line(&self) -> String {
        self.status_cells().join("   ·   ")
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        self.keep = env.backups.clone();
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Save(false) => self.save(),
                Cmd::Save(true) => self.save_as(),
                Cmd::Reload => self.request_load(),
                Cmd::Undo => self.history(ui.ctx(), false),
                Cmd::Redo => self.history(ui.ctx(), true),
                Cmd::Find => {
                    self.find_open = true;
                    self.find_focus = true;
                }
                Cmd::FindNext => self.step(true),
                Cmd::FindPrev => self.step(false),
                Cmd::GoToLine => {
                    self.goto_open = true;
                    self.goto_focus = true;
                }
                _ => {}
            }
        }
        ui.horizontal_wrapped(|ui| {
            chrome::session_buttons(ui, env, actions, chrome::recent_of("edit", &self.file, "", ""));
            ui.separator();
            if chrome::tool_button(ui, "💾", "Save", false, !self.read_only && (self.dirty() || self.file.is_empty())).clicked() {
                self.save();
            }
            if chrome::tool_button(ui, "⎘", "Save As", false, !self.read_only).clicked() {
                self.save_as();
            }
            if chrome::tool_button(ui, "↻", "Reload", false, !self.file.is_empty()).clicked() {
                self.request_load();
            }
            ui.separator();
            if chrome::tool_button(ui, "🔍", "Find", self.find_open, true).clicked() {
                self.find_open = !self.find_open;
                self.find_focus = self.find_open;
            }
        });
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 90.0).max(120.0);
            let r = ui.add(TextEdit::singleline(&mut self.path).desired_width(w).hint_text("File path"));
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.request_load();
            }
            if ui.button("Browse…").clicked() {
                if let Some(p) = rfd::FileDialog::new().pick_file() {
                    self.path = p.to_string_lossy().into_owned();
                    self.request_load();
                }
            }
        });
        if self.find_open {
            ui.horizontal(|ui| {
                ui.label("Find:");
                let r = ui.add(TextEdit::singleline(&mut self.find).desired_width(240.0));
                if std::mem::take(&mut self.find_focus) {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    let back = ui.input(|i| i.modifiers.shift);
                    self.step(!back);
                    r.request_focus();
                }
                ui.checkbox(&mut self.case, "Case");
                if ui.button("◀").clicked() {
                    self.step(false);
                }
                if ui.button("▶").clicked() {
                    self.step(true);
                }
                self.update_matches();
                let n = self.matches.len();
                ui.label(if n == 0 { "No matches".into() } else { format!("{} of {n}", self.current + 1) });
                if ui.button("✕").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.find_open = false;
                }
            });
        }
        if self.goto_open {
            ui.horizontal(|ui| {
                ui.label("Go to line:");
                let r = ui.add(TextEdit::singleline(&mut self.goto).desired_width(90.0));
                if std::mem::take(&mut self.goto_focus) {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if enter || ui.button("Go").clicked() {
                    if let Ok(n) = self.goto.trim().parse::<usize>() {
                        self.cursor = line_start(&self.text, n.max(1));
                        self.reveal = Some(self.cursor);
                        self.goto_open = false;
                    }
                }
                if ui.button("✕").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.goto_open = false;
                }
            });
        }
        ui.separator();
        self.update_matches();
        self.editor(ui, env);
    }

    fn editor(&mut self, ui: &mut egui::Ui, env: &Env) {
        let font = FontId::new(env.font, crate::theme::mono(crate::formats::tab_width(&self.file)));
        let paint = Paint {
            lang: self.lang(),
            dark: env.dark,
            font: font.clone(),
            color: ui.visuals().text_color(),
            matches: &self.matches,
            len: self.find.chars().count(),
            current: (!self.matches.is_empty()).then_some(self.current),
            mark: env.pal.arrow.gamma_multiply(0.7),
        };
        let style_key = (paint.lang.name(), env.dark, env.font.to_bits(), paint.font.family.clone(), self.matched_for, self.current);
        let cache = &mut self.cache;
        let mut layouter = |ui: &egui::Ui, buf: &dyn TextBuffer, _wrap: f32| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (buf.as_str(), &style_key).hash(&mut h);
            let key = h.finish();
            if cache.as_ref().is_none_or(|c| c.0 != key) {
                *cache = Some((key, layout(buf.as_str(), &paint)));
            }
            let job = cache.as_ref().map(|c| c.1.clone()).unwrap_or_default();
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let digits = self.text.split('\n').count().to_string().len().max(3);
        let gutter = if env.line_numbers { digits as f32 * env.font * 0.62 + 16.0 } else { 0.0 };
        let text = &mut self.text;
        let read_only = self.read_only;
        let reveal = self.reveal.take();
        let mut cursor = None;
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let rows = (ui.available_height() / ui.fonts_mut(|f| f.row_height(&font))) as usize;
            let view = ui.clip_rect();
            ui.horizontal_top(|ui| {
                ui.add_space(gutter);
                let id = ui.make_persistent_id(("editor", self.loads));
                self.editor_id = Some(id);
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                let mut out = TextEdit::multiline(text)
                    .id(id)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .interactive(!read_only)
                    .layouter(&mut layouter)
                    .show(ui);
                cursor = out.cursor_range.map(|r| r.primary.index.0);
                if env.auto_indent && enter && out.response.changed() {
                    if let Some(at) = cursor.and_then(|c| indent_new_line(text, c)) {
                        out.state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
                        out.state.clone().store(ui.ctx(), id);
                        cursor = Some(at);
                        ui.ctx().request_repaint();
                    }
                }
                if let Some(at) = reveal {
                    let r = out.galley.pos_from_cursor(CCursor::new(at)).translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(r.expand2(Vec2::new(40.0, 0.0)), Some(Align::Center));
                    ui.ctx().request_repaint();
                }
                if env.line_numbers {
                    // the numbers stay at the left edge while the text scrolls sideways
                    let p = ui.painter();
                    let strip = Rect::from_min_max(view.min, Pos2::new(view.min.x + gutter, view.max.y));
                    p.rect_filled(strip, 0.0, ui.visuals().panel_fill);
                    for (i, row) in out.galley.rows.iter().enumerate() {
                        let r = row.rect().translate(out.galley_pos.to_vec2());
                        if r.max.y >= view.min.y && r.min.y <= view.max.y {
                            p.text(Pos2::new(strip.max.x - 8.0, r.center().y), Align2::RIGHT_CENTER, (i + 1).to_string(), FontId::monospace(env.font * 0.85), env.pal.gutter);
                        }
                    }
                }
            });
        });
        if let Some(c) = cursor {
            self.cursor = c;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_text_and_lines() {
        assert_eq!(find_all("Abc abc ABC", "abc", false), [0, 4, 8]);
        assert_eq!(find_all("Abc abc", "abc", true), [4]);
        assert_eq!(find_all("é é", "É", false), [0, 2]);
        assert!(find_all("abc", "", false).is_empty());
        let t = "one\ntwo\nthree";
        assert_eq!((line_start(t, 1), line_start(t, 2), line_start(t, 3), line_start(t, 99)), (0, 4, 8, 8));
        assert_eq!(line_col(t, 5), (2, 2));
    }

    #[test]
    fn a_new_line_takes_the_indent_above() {
        let mut t = String::from("é\n\t  two\n\nrest");
        assert_eq!(indent_new_line(&mut t, 9), Some(12));
        assert_eq!(t, "é\n\t  two\n\t  \nrest");
        let mut t = String::from("one\n");
        assert_eq!(indent_new_line(&mut t, 4), None);
        assert_eq!(indent_new_line(&mut t, 2), None);
    }

    #[test]
    fn enter_indents_and_undo_takes_it_back_in_the_real_editor() {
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
            backups: Default::default(),
            auto_indent: true,
        };
        let mut t = TextEditTab::from_text("    one");
        let mut time = 0.0;
        let mut frame = |t: &mut TextEditTab, events: Vec<egui::Event>| {
            time += 2.0;
            let input = egui::RawInput { events, time: Some(time), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), ..Default::default() };
            // nothing is drawn here, so the new textures are dropped on purpose
            ctx.run_ui(input, |ui| t.editor(ui, &env)).textures_delta.clear();
        };
        frame(&mut t, Vec::new());
        let id = t.editor_id.unwrap();
        ctx.memory_mut(|m| m.request_focus(id));
        let mut state = TextEditState::load(&ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(7))));
        state.store(&ctx, id);
        frame(&mut t, Vec::new());
        frame(&mut t, vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        assert_eq!(t.text, "    one\n    ");
        assert_eq!(t.cursor, 12);
        frame(&mut t, Vec::new());
        frame(&mut t, Vec::new());
        t.history(&ctx, false);
        assert_eq!(t.text, "    one");
        t.history(&ctx, true);
        assert_eq!(t.text, "    one\n    ");
    }

    #[test]
    fn undo_does_not_bring_back_the_file_open_before() {
        let dir = std::env::temp_dir().join(format!("diffwright-undo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let [a, b] = ["a.txt", "b.txt"].map(|n| dir.join(n).to_string_lossy().into_owned());
        std::fs::write(&a, "first").unwrap();
        std::fs::write(&b, "second").unwrap();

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
            backups: Default::default(),
            auto_indent: true,
        };
        let mut t = TextEditTab::new(&a);
        let mut time = 0.0;
        let mut frame = |t: &mut TextEditTab| {
            time += 2.0;
            let input = egui::RawInput { time: Some(time), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))), ..Default::default() };
            ctx.run_ui(input, |ui| t.editor(ui, &env)).textures_delta.clear();
            if let Some(id) = t.editor_id {
                ctx.memory_mut(|m| m.request_focus(id));
            }
        };
        frame(&mut t);
        frame(&mut t);
        t.path = b.clone();
        t.load();
        frame(&mut t);
        frame(&mut t);
        t.history(&ctx, false);
        assert_eq!(t.text, "second");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_with_the_line_ends_it_read_and_guards_the_file() {
        let dir = std::env::temp_dir().join(format!("diffwright-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.txt").to_string_lossy().into_owned();
        std::fs::write(&p, b"\xEF\xBB\xBFone\r\ntwo\r\n").unwrap();
        let mut t = TextEditTab::new(&p);
        assert!(t.text == "one\ntwo\n" && t.crlf && t.bom && !t.dirty());
        t.text.push_str("three\n");
        assert!(t.dirty());
        t.save();
        assert_eq!(std::fs::read(&p).unwrap(), b"\xEF\xBB\xBFone\r\ntwo\r\nthree\r\n");
        assert!(!t.dirty());

        // changed by someone else: the first save only warns
        t.mtime = None;
        t.text = "mine\n".into();
        t.save();
        assert!(t.dirty() && t.overwrite_armed);
        t.save();
        assert!(!t.dirty());

        // mixed line ends are left as they are
        std::fs::write(&p, b"a\r\nb\n").unwrap();
        let mut t = TextEditTab::new(&p);
        t.save();
        assert!(!t.crlf && t.bytes_to_write() == "a\r\nb\n");

        std::fs::write(&p, [0x63, 0xE9]).unwrap();
        let mut t = TextEditTab::new(&p);
        t.text = "changed".into();
        t.save();
        assert_eq!(std::fs::read(&p).unwrap(), [0x63, 0xE9]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
