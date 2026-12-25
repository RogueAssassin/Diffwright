#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod about;
mod backup;
mod colors;
mod keys;
mod chrome;
mod demo;
mod diff;
mod foldercmp;
mod formats;
mod hexcmp;
mod home;
mod icon;
mod imagecmp;
mod mergecmp;
mod mods;
mod panels;
mod settings;
mod shellmenu;
mod syntax;
mod table;
mod tablecmp;
mod textcmp;
mod textedit;
mod sync;
mod foldermerge;
mod version;
mod media;
mod registry;
mod regcmp;
mod versioncmp;
mod mergedir;
mod synccmp;
mod options;
mod tools;
mod update;
mod theme;
mod util;

use diff::DiffOptions;
use eframe::egui;
use settings::{Recent, Settings};
use std::path::Path;
use std::sync::{Arc, Mutex};
use theme::Theme;

pub const APP_NAME: &str = "Diffwright";
const APP_ID: &str = "app.diffwright.compare";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Folder,
    Hex,
    Image,
    Merge,
    Table,
    Edit,
    Sync,
    FolderMerge,
    Version,
    Media,
    Registry,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Folder => "folder",
            Kind::Hex => "hex",
            Kind::Image => "image",
            Kind::Merge => "merge",
            Kind::Table => "table",
            Kind::Edit => "edit",
            Kind::Sync => "sync",
            Kind::FolderMerge => "foldermerge",
            Kind::Version => "version",
            Kind::Media => "media",
            Kind::Registry => "registry",
        }
    }
    fn from_key(s: &str) -> Option<Kind> {
        Some(match s {
            "text" => Kind::Text,
            "folder" => Kind::Folder,
            "hex" => Kind::Hex,
            "image" => Kind::Image,
            "merge" => Kind::Merge,
            "table" => Kind::Table,
            "edit" => Kind::Edit,
            "sync" => Kind::Sync,
            "foldermerge" => Kind::FolderMerge,
            "version" => Kind::Version,
            "media" => Kind::Media,
            "registry" => Kind::Registry,
            _ => return None,
        })
    }
}

/// Things a tab asks the application to do.
pub enum Action {
    Open(Kind, String, String),
    OpenRecent(Recent),
    New(Kind),
    Demo(Kind),
    Home,
    SaveSession(String, Recent),
    DeleteSession(usize),
    DeleteRecent(usize),
    /// Say something in the status bar.
    Notice(String),
}

/// Things the menus and keys ask the comparison in front to do.
#[derive(Clone, Copy)]
pub enum Cmd {
    Next,
    Prev,
    /// true: left to right
    Copy(bool),
    Swap,
    Reload,
    /// true: the right side
    Save(bool),
    DiffsOnly,
    EditMode,
    Find,
    FindNext,
    FindPrev,
    GoToLine,
    Undo,
    Redo,
}

/// Lines for the information panel: a name and its value.
pub type Info = Vec<(&'static str, String)>;

/// Shared drawing settings handed to every tab.
pub struct Env {
    /// The user's own shortcuts, for tooltips.
    pub keys: keys::Custom,
    pub pal: util::Palette,
    pub font: f32,
    pub line_numbers: bool,
    pub dark: bool,
    /// Files used in recent text comparisons, for the drop-down beside each path.
    pub recent: Vec<String>,
    /// Saved sessions and the last few comparisons of any kind, for the Sessions menu.
    pub sessions: Vec<(String, Recent)>,
    pub recent_runs: Vec<Recent>,
    pub confirm: settings::Confirm,
    pub backups: settings::Backups,
    pub auto_indent: bool,
}

pub(crate) enum Body {
    Home,
    Text(Box<textcmp::TextTab>),
    Folder(Box<foldercmp::FolderTab>),
    Hex(Box<hexcmp::HexTab>),
    Image(Box<imagecmp::ImageTab>),
    Merge(Box<mergecmp::MergeTab>),
    Table(Box<tablecmp::TableTab>),
    Edit(Box<textedit::TextEditTab>),
    Sync(Box<synccmp::SyncTab>),
    FolderMerge(Box<mergedir::MergeDirTab>),
    Version(Box<versioncmp::VersionTab>),
    Registry(Box<regcmp::RegistryTab>),
}

impl Body {
    pub(crate) fn kind(&self) -> Option<Kind> {
        Some(match self {
            Body::Home => return None,
            Body::Text(_) => Kind::Text,
            Body::Folder(_) => Kind::Folder,
            Body::Hex(_) => Kind::Hex,
            Body::Image(_) => Kind::Image,
            Body::Merge(_) => Kind::Merge,
            Body::Table(_) => Kind::Table,
            Body::Edit(_) => Kind::Edit,
            Body::Sync(_) => Kind::Sync,
            Body::FolderMerge(_) => Kind::FolderMerge,
            Body::Version(t) => if t.media { Kind::Media } else { Kind::Version },
            Body::Registry(_) => Kind::Registry,
        })
    }

    pub(crate) fn unsaved(&self) -> bool {
        matches!(self, Body::Text(t) if t.left_dirty || t.right_dirty) || matches!(self, Body::Edit(t) if t.dirty()) || matches!(self, Body::Merge(t) if t.dirty()) || matches!(self, Body::Sync(t) if t.busy()) || matches!(self, Body::FolderMerge(t) if t.busy())
    }

    pub(crate) fn info(&self) -> Info {
        match self {
            Body::Home => Vec::new(),
            Body::Text(t) => t.info(),
            Body::Folder(t) => t.info(),
            Body::Hex(t) => t.info(),
            Body::Image(t) => t.info(),
            Body::Merge(t) => t.info(),
            Body::Table(t) => t.info(),
            Body::Edit(t) => t.info(),
            Body::Sync(t) => t.info(),
            Body::FolderMerge(t) => t.info(),
            Body::Version(t) => t.info(),
            Body::Registry(t) => t.info(),
        }
    }

    /// The two paths of the comparison (the left and right panes), for mod commands.
    pub(crate) fn paths(&self) -> Option<(String, String)> {
        Some(match self {
            Body::Home => return None,
            Body::Text(t) => (t.left_path.clone(), t.right_path.clone()),
            Body::Folder(t) => (t.left.clone(), t.right.clone()),
            Body::Hex(t) => (t.left_path.clone(), t.right_path.clone()),
            Body::Image(t) => (t.left_path.clone(), t.right_path.clone()),
            Body::Merge(t) => (t.left_path.clone(), t.right_path.clone()),
            Body::Table(t) => (t.left_path.clone(), t.right_path.clone()),
            Body::Edit(t) => (t.file.clone(), String::new()),
            Body::Sync(t) => (t.left.clone(), t.right.clone()),
            Body::FolderMerge(t) => (t.left.clone(), t.right.clone()),
            Body::Version(t) => (t.left_path.clone(), t.right_path.clone()),
            Body::Registry(t) => (t.left.clone(), t.right.clone()),
        })
    }

    /// The status bar's cells, left to right.
    pub(crate) fn status_cells(&self) -> Vec<String> {
        match self {
            Body::Text(t) => t.status_cells(),
            Body::Edit(t) => t.status_cells(),
            _ => vec![self.status()],
        }
    }

    pub(crate) fn status(&self) -> String {
        match self {
            Body::Home => "Drop two files or two folders onto the window to compare them".into(),
            Body::Text(t) => t.status_line(),
            Body::Folder(t) => t.status_line(),
            Body::Hex(t) => t.status_line(),
            Body::Image(t) => t.status_line(),
            Body::Merge(t) => t.status_line(),
            Body::Table(t) => t.status_line(),
            Body::Edit(t) => t.status_line(),
            Body::Sync(t) => t.status_line(),
            Body::FolderMerge(t) => t.status_line(),
            Body::Version(t) => t.status_line(),
            Body::Registry(t) => t.status_line(),
        }
    }

    /// The two paths and kind, to reopen a closed tab.
    fn recent(&self) -> Option<Recent> {
        let none = String::new();
        let (left, right, base) = match self {
            Body::Home => return None,
            Body::Text(t) => (&t.left_path, &t.right_path, None),
            Body::Folder(t) => (&t.left, &t.right, None),
            Body::Hex(t) => (&t.left_path, &t.right_path, None),
            Body::Image(t) => (&t.left_path, &t.right_path, None),
            Body::Merge(t) => (&t.left_path, &t.right_path, Some(&t.base_path)),
            Body::Table(t) => (&t.left_path, &t.right_path, None),
            Body::Edit(t) => (&t.file, &none, None),
            Body::Sync(t) => (&t.left, &t.right, None),
            Body::FolderMerge(t) => (&t.left, &t.right, Some(&t.base)),
            Body::Version(t) => (&t.left_path, &t.right_path, None),
            Body::Registry(t) => (&t.left, &t.right, None),
        };
        (!left.is_empty() || !right.is_empty()).then(|| Recent {
            kind: self.kind().map(Kind::key).unwrap_or_default().into(),
            left: left.clone(),
            right: right.clone(),
            base: base.cloned().unwrap_or_default(),
            ..Default::default()
        })
    }
}

pub(crate) struct Tab {
    pub(crate) id: u64,
    pub(crate) body: Body,
}

impl Tab {
    pub(crate) fn title(&self) -> String {
        match &self.body {
            Body::Home => "Home".into(),
            Body::Text(t) => t.title(),
            Body::Folder(t) => t.title(),
            Body::Hex(t) => t.title(),
            Body::Image(t) => t.title(),
            Body::Merge(t) => t.title(),
            Body::Table(t) => t.title(),
            Body::Edit(t) => t.title(),
            Body::Sync(t) => t.title(),
            Body::FolderMerge(t) => t.title(),
            Body::Version(t) => t.title(),
            Body::Registry(t) => t.title(),
        }
    }
}

#[derive(Default)]
struct Cli {
    screenshot: Option<String>,
    demo: Option<Kind>,
    /// with --screenshot: run these commands first, e.g. --show about
    show: Vec<String>,
    positional: Vec<String>,
}

fn parse_args() -> Cli {
    let mut cli = Cli::default();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--screenshot" => cli.screenshot = it.next(),
            "--demo" => cli.demo = it.next().and_then(|s| Kind::from_key(&s)),
            "--show" => cli.show.extend(it.next()),
            // Explorer right-click menu: remember a left side, then compare the clicked item with it
            "--select-left" => {
                if let Some(p) = it.next() {
                    shellmenu::select_left(&p);
                }
                std::process::exit(0);
            }
            "--compare-left" => {
                if let Some(right) = it.next() {
                    cli.positional.extend(shellmenu::take_left());
                    cli.positional.push(right);
                }
            }
            // used when making installers: --export-icon icon.png 256
            "--export-icon" => {
                let (Some(p), size) = (it.next(), it.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(256)) else {
                    std::process::exit(2);
                };
                let icon = icon::app_icon(size.clamp(16, 1024));
                let saved = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba).map(|img| img.save(&p));
                std::process::exit(if matches!(saved, Some(Ok(()))) { 0 } else { 1 });
            }
            _ => cli.positional.push(a),
        }
    }
    cli
}

struct ShotState {
    frames: u32,
    requested: bool,
    path: String,
    result: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

pub(crate) struct App {
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active: usize,
    next_id: u64,
    pub(crate) settings: Settings,
    pub(crate) persist: bool,
    pub(crate) theme: Theme,
    pub(crate) show_settings: bool,
    pub(crate) show_about: bool,
    pub(crate) quick_left: String,
    pub(crate) quick_right: String,
    applied: Option<(bool, u32, Option<String>)>,
    shot: Option<ShotState>,
    show_on_start: Vec<String>,
    pub(crate) message: String,
    pub(crate) closed: Vec<Recent>,
    /// Waiting for the user to agree to lose changes: a tab id, or None for exit.
    pub(crate) confirm: Option<Option<u64>>,
    /// The saved session waiting for a yes before it is forgotten.
    pub(crate) forgetting: Option<String>,
    pub(crate) quit_anyway: bool,
    pub(crate) update: update::State,
    /// The user asked for this check, so say how it went in the status bar.
    pub(crate) update_manual: bool,
    update_started: bool,
    pub(crate) home_sel: Option<home::HomeSel>,
    pub(crate) home_filter: String,
    /// The launcher tile the pointer was over, so files dropped on it open that tool.
    pub(crate) home_hover: Option<&'static str>,
    pub(crate) log: Vec<String>,
    pub(crate) options_page: &'static str,
    /// The command waiting for new keys on the Shortcuts page, and what the page last had to say.
    pub(crate) capturing: Option<&'static str>,
    pub(crate) keys_note: String,
    last_title: String,
}

impl App {
    fn new(cli: Cli) -> Self {
        let persist = cli.screenshot.is_none();
        let settings = if persist { Settings::load() } else { Settings::default() };
        if persist {
            formats::set(&settings.formats);
            mods::set_disabled(&settings.mods_disabled);
            mods::reload();
        }
        let mut app = App {
            tabs: vec![],
            active: 0,
            next_id: 1,
            theme: Theme::new(settings.dark),
            settings,
            persist,
            show_settings: false,
            show_about: false,
            quick_left: String::new(),
            quick_right: String::new(),
            applied: None,
            shot: cli.screenshot.map(|path| ShotState { frames: 0, requested: false, path, result: Arc::new(Mutex::new(None)) }),
            show_on_start: cli.show,
            message: String::new(),
            closed: Vec::new(),
            confirm: None,
            forgetting: None,
            quit_anyway: false,
            update: update::State::Idle,
            update_manual: false,
            update_started: false,
            home_sel: None,
            home_filter: String::new(),
            home_hover: None,
            log: Vec::new(),
            options_page: "general",
            capturing: None,
            keys_note: String::new(),
            last_title: String::new(),
        };
        app.log(format!("{APP_NAME} {} started", env!("CARGO_PKG_VERSION")));
        app.push(Body::Home);
        if let Some(k) = cli.demo {
            app.demo(k);
        } else {
            app.take_paths(cli.positional);
        }
        app
    }

    fn push(&mut self, body: Body) {
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab { id, body });
        self.active = self.tabs.len() - 1;
    }

    pub(crate) fn kind(&self) -> Option<Kind> {
        self.tabs[self.active].body.kind()
    }

    /// Closes a tab; asks first when it holds unsaved text. The Home tab stays.
    pub(crate) fn close_tab(&mut self, i: usize, discard: bool) {
        if i == 0 || i >= self.tabs.len() {
            return;
        }
        if !discard && self.tabs[i].body.unsaved() {
            self.confirm = Some(Some(self.tabs[i].id));
            return;
        }
        let tab = self.tabs.remove(i);
        self.closed.extend(tab.body.recent());
        if self.active > i || self.active >= self.tabs.len() {
            self.active -= 1;
        }
    }

    /// Paths from the command line, a drop or the Open dialog.
    pub(crate) fn take_paths(&mut self, paths: Vec<String>) {
        if paths.len() >= 2 {
            self.open_auto(&paths[0], &paths[1]);
        } else if let Some(p) = paths.into_iter().next() {
            if self.quick_left.is_empty() {
                self.quick_left = p;
            } else {
                self.quick_right = p;
            }
            self.active = 0;
        }
    }

    /// Files dropped on a launcher tile open that tool with them.
    fn drop_on_tool(&mut self, tool: &tools::Tool, paths: Vec<String>) {
        match (tool.kind, paths.as_slice()) {
            (None, _) => self.message = format!("{} is planned: {}.", tool.title, tool.planned),
            (Some(k), [l, r, ..]) => self.open(k, l, r, true),
            (Some(k), [l]) => self.open(k, l, "", k == Kind::Edit),
            (Some(_), []) => {}
        }
    }

    /// The window title names the tab and its tool, like "Left - Text Compare - Diffwright".
    fn sync_title(&mut self, ctx: &egui::Context) {
        let tab = &self.tabs[self.active];
        let title = match tab.body.kind() {
            None => format!("Home - {APP_NAME}"),
            Some(k) => format!("{} - {} - {APP_NAME}", tab.title(), tools::by_kind(k).title),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    /// Adds a line to the log shown under folder comparisons.
    pub(crate) fn reload_mods(&mut self) {
        mods::set_disabled(&self.settings.mods_disabled);
        mods::reload();
        let n = mods::list().iter().filter(|m| m.3).count();
        self.log(format!("Mods reloaded: {n} active"));
    }

    pub(crate) fn run_mod_command(&mut self, c: &mods::CommandDef) {
        if !self.settings.allow_mod_programs {
            return;
        }
        let Some((l, r)) = self.tabs.get(self.active).and_then(|t| t.body.paths()) else { return };
        match mods::run_command(c, &l, &r) {
            Ok(()) => self.log(format!("Mod command: {} ({})", c.title, c.program)),
            Err(e) => self.message = e,
        }
    }

    pub(crate) fn log(&mut self, text: impl AsRef<str>) {
        let stamp = util::fmt_time(Some(std::time::SystemTime::now()));
        self.log.push(format!("{stamp} UTC  {}", text.as_ref()));
        if self.log.len() > 500 {
            self.log.remove(0);
        }
    }

    fn opts(&self) -> DiffOptions {
        DiffOptions {
            ignore_case: self.settings.ignore_case,
            ignore_edge_ws: self.settings.minor_edge_ws,
            ignore_all_ws: self.settings.ignore_all_ws,
            ignore_blank_lines: self.settings.minor_blank_lines,
            ignore_unimportant: self.settings.ignore_minor,
        }
    }

    fn open(&mut self, kind: Kind, l: &str, r: &str, record: bool) {
        let body = match kind {
            Kind::Text => {
                let mut t = textcmp::TextTab::new(l, r, self.opts(), self.settings.patience);
                t.context_lines = self.settings.context_lines;
                t.syntax_on = self.settings.syntax_default;
                t.show_ws = self.settings.show_ws_default;
                t.auto_indent = self.settings.auto_indent;
                t.filtered_counts = self.settings.filtered_counts;
                Body::Text(Box::new(t))
            }
            Kind::Folder => Body::Folder(Box::new(foldercmp::FolderTab::new(l, r, self.settings.folder))),
            Kind::Hex => Body::Hex(Box::new(hexcmp::HexTab::new(l, r))),
            Kind::Image => Body::Image(Box::new(imagecmp::ImageTab::new(l, r))),
            Kind::Merge => Body::Merge(Box::new(mergecmp::MergeTab::new("", l, r))),
            Kind::Edit => Body::Edit(Box::new(textedit::TextEditTab::new(l))),
            Kind::Sync => Body::Sync(Box::new(synccmp::SyncTab::new(l, r))),
            Kind::FolderMerge => Body::FolderMerge(Box::new(mergedir::MergeDirTab::new("", l, r))),
            Kind::Version => Body::Version(Box::new(versioncmp::VersionTab::new(l, r, false))),
            Kind::Media => Body::Version(Box::new(versioncmp::VersionTab::new(l, r, true))),
            Kind::Registry => Body::Registry(Box::new(regcmp::RegistryTab::new(l, r))),
            Kind::Table => Body::Table(Box::new(tablecmp::TableTab::new(l, r, self.settings.table))),
        };
        self.log(format!("Load comparison: {l} <-> {r}"));
        if record && (!l.is_empty() || !r.is_empty()) {
            self.settings.push_recent(Recent { kind: kind.key().into(), left: l.into(), right: r.into(), ..Default::default() });
        }
        self.push(body);
    }

    pub(crate) fn open_auto(&mut self, l: &str, r: &str) {
        let (lp, rp) = (Path::new(l), Path::new(r));
        self.message.clear();
        if lp.is_dir() && rp.is_dir() {
            self.open(Kind::Folder, l, r, true);
        } else if let Some((a, b)) = detect_pair(l, r) {
            // with one side missing, the tool is chosen from the file that is there
            let (lp, rp) = (Path::new(a), Path::new(b));
            let forced = match (formats::tool_for(a), formats::tool_for(b)) {
                (Some(a), Some(b)) if a == b => Some(a),
                _ => None,
            };
            let kind = if let Some(t) = forced {
                match t.as_str() {
                    "hex" => Kind::Hex,
                    "image" => Kind::Image,
                    "version" => Kind::Version,
                    "media" => Kind::Media,
                    "registry" => Kind::Registry,
                    "table" => Kind::Table,
                    _ => Kind::Text,
                }
            } else if self.settings.table_for_csv && table::is_table_file(a) && table::is_table_file(b) {
                Kind::Table
            } else if util::is_image(a) && util::is_image(b) {
                Kind::Image
            } else if util::looks_binary(lp) || util::looks_binary(rp) {
                Kind::Hex
            } else {
                Kind::Text
            };
            self.open(kind, l, r, true);
        } else {
            self.message = "Pick two files or two folders (both of the same kind).".into();
        }
    }

    fn demo(&mut self, kind: Kind) {
        self.log(format!("Load comparison: sample {}", tools::by_kind(kind).title));
        let body = match kind {
            Kind::Text => Body::Text(Box::new(textcmp::TextTab::from_text(demo::LEFT_CODE, demo::RIGHT_CODE, self.opts()))),
            Kind::Folder => {
                let (l, r) = demo::make_folders();
                Body::Folder(Box::new(foldercmp::FolderTab::new(&l, &r, self.settings.folder)))
            }
            Kind::Hex => {
                let (l, r) = demo::hex_pair();
                Body::Hex(Box::new(hexcmp::HexTab::from_bytes(l, r)))
            }
            Kind::Image => {
                let (l, r) = demo::image_pair();
                Body::Image(Box::new(imagecmp::ImageTab::from_images(l, r)))
            }
            Kind::Merge => Body::Merge(Box::new(mergecmp::MergeTab::from_text(demo::BASE_CODE, demo::LEFT_CODE, demo::MERGE_RIGHT))),
            Kind::Edit => Body::Edit(Box::new(textedit::TextEditTab::from_text(demo::LEFT_CODE))),
            Kind::Sync => {
                let (l, r) = demo::make_folders();
                Body::Sync(Box::new(synccmp::SyncTab::new(&l, &r)))
            }
            Kind::FolderMerge => {
                let [b, l, r] = demo::make_merge_folders();
                Body::FolderMerge(Box::new(mergedir::MergeDirTab::new(&b, &l, &r)))
            }
            Kind::Version => {
                let (l, r) = demo::version_pair();
                Body::Version(Box::new(versioncmp::VersionTab::from_details(l, r, false)))
            }
            Kind::Media => {
                let (l, r) = demo::media_pair();
                Body::Version(Box::new(versioncmp::VersionTab::from_details(l, r, true)))
            }
            Kind::Registry => Body::Registry(Box::new(regcmp::RegistryTab::from_text(demo::REG_LEFT, demo::REG_RIGHT))),
            Kind::Table => Body::Table(Box::new(tablecmp::TableTab::from_text(demo::LEFT_TABLE, demo::RIGHT_TABLE, self.settings.table))),
        };
        self.push(body);
    }

    pub(crate) fn handle(&mut self, a: Action) {
        match a {
            Action::Open(k, l, r) => self.open(k, &l, &r, true),
            Action::OpenRecent(r) => {
                if let Some(k) = Kind::from_key(&r.kind) {
                    if k == Kind::FolderMerge {
                        self.push(Body::FolderMerge(Box::new(mergedir::MergeDirTab::new(&r.base, &r.left, &r.right))));
                    } else if k == Kind::Merge {
                        self.push(Body::Merge(Box::new(mergecmp::MergeTab::new(&r.base, &r.left, &r.right))));
                    } else {
                        self.open(k, &r.left, &r.right, true);
                    }
                }
            }
            Action::New(Kind::Merge) => self.push(Body::Merge(Box::new(mergecmp::MergeTab::new("", "", "")))),
            Action::New(k) => self.open(k, "", "", false),
            Action::Demo(k) => self.demo(k),
            Action::Home => self.active = 0,
            Action::Notice(s) => self.message = s,
            Action::DeleteRecent(i) => {
                if i < self.settings.recent.len() {
                    self.settings.recent.remove(i);
                }
            }
            Action::SaveSession(name, recent) => {
                self.settings.sessions.retain(|s| s.name != name);
                self.settings.sessions.insert(0, settings::Session { name: name.clone(), recent });
                self.message = format!("Saved session \"{name}\"");
            }
            Action::DeleteSession(i) => {
                if let Some(s) = self.settings.sessions.get(i) {
                    if self.settings.confirm.forget {
                        self.forgetting = Some(s.name.clone());
                    } else {
                        self.settings.sessions.remove(i);
                    }
                }
            }
        }
    }

    pub(crate) fn command(&mut self, cmd: Cmd) {
        match &mut self.tabs[self.active].body {
            Body::Home => {}
            Body::Text(t) => t.command(cmd),
            Body::Folder(t) => t.command(cmd),
            Body::Hex(t) => t.command(cmd),
            Body::Image(t) => t.command(cmd),
            Body::Merge(t) => t.command(cmd),
            Body::Table(t) => t.command(cmd),
            Body::Edit(t) => t.command(cmd),
            Body::Sync(t) => t.command(cmd),
            Body::FolderMerge(t) => t.command(cmd),
            Body::Version(t) => t.command(cmd),
            Body::Registry(t) => t.command(cmd),
        }
    }

    pub(crate) fn body_ui(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let mut recent: Vec<String> = Vec::new();
        for r in self.settings.recent.iter().filter(|r| r.kind == "text") {
            for p in [&r.left, &r.right] {
                if !p.is_empty() && !recent.contains(p) {
                    recent.push(p.clone());
                }
            }
        }
        recent.truncate(12);
        let env = Env { pal: colors::palette(self.settings.dark, &self.settings.colors), font: self.settings.font_size, line_numbers: self.settings.gutter_numbers, dark: self.settings.dark, recent, sessions: self.settings.sessions.iter().map(|s| (s.name.clone(), s.recent.clone())).collect(), recent_runs: self.settings.recent.iter().take(8).cloned().collect(), confirm: self.settings.confirm, backups: self.settings.backups.clone(), auto_indent: self.settings.auto_indent, keys: self.settings.keys.clone() };
        let idx = self.active;
        let id = self.tabs[idx].id;
        ui.push_id(id, |ui| {
            // Take the body out so `self` stays usable for the Home page.
            let mut body = std::mem::replace(&mut self.tabs[idx].body, Body::Home);
            match &mut body {
                Body::Home => self.home(ui, actions),
                Body::Text(t) => t.ui(ui, &env, actions),
                Body::Folder(t) => t.ui(ui, &env, actions),
                Body::Hex(t) => t.ui(ui, &env, actions),
                Body::Image(t) => t.ui(ui, &env, actions),
                Body::Merge(t) => t.ui(ui, &env, actions),
                Body::Table(t) => t.ui(ui, &env, actions),
                Body::Edit(t) => t.ui(ui, &env, actions),
                Body::Sync(t) => t.ui(ui, &env, actions),
                Body::FolderMerge(t) => t.ui(ui, &env, actions),
                Body::Version(t) => t.ui(ui, &env, actions),
                Body::Registry(t) => t.ui(ui, &env, actions),
            }
            self.tabs[idx].body = body;
        });
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let def = if self.settings.theme_mod.is_empty() { None } else { mods::theme_named(&self.settings.theme_mod) };
        if let Some(d) = &def {
            self.settings.dark = d.dark;
        }
        let key = (self.settings.dark, (self.settings.font_size * 10.0) as u32, Some(def.as_ref().map(|d| format!("{}{:?}", d.name, d.colors)).unwrap_or_else(|| format!("{:?}", self.settings.colors))));
        if self.applied.as_ref() != Some(&key) {
            self.applied = Some(key);
            self.theme = match &def {
                Some(d) => Theme::from_def(d),
                None => colors::theme(self.settings.dark, &self.settings.colors),
            };
            self.theme.apply(ctx, self.settings.font_size);
        }
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        if self.shot.is_some() {
            for id in std::mem::take(&mut self.show_on_start) {
                self.run(ctx, &id);
            }
        }
        let Some(s) = self.shot.as_mut() else { return };
        ctx.request_repaint();
        s.frames += 1;
        if !s.requested && s.frames >= 120 {
            s.requested = true;
            let slot = s.result.clone();
            ctx.request_screenshot(move |img| {
                *slot.lock().unwrap() = Some(img);
            });
        }
        let got = s.result.lock().unwrap().take();
        if let Some(img) = got {
            let [w, h] = img.resolution();
            let bytes: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            if let Some(dir) = Path::new(&s.path).parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let ok = image::save_buffer(&s.path, &bytes, w as u32, h as u32, image::ColorType::Rgba8).is_ok();
            std::process::exit(if ok { 0 } else { 1 });
        }
        if s.frames > 2400 {
            std::process::exit(2);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.screenshot_step(&ctx);

        // closing the window with unsaved text asks first
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_anyway && self.tabs.iter().any(|t| t.body.unsaved()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(None);
        }

        let dropped: Vec<String> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_string_lossy().into_owned()).collect());
        if !dropped.is_empty() {
            match (self.active, self.home_hover.and_then(tools::by_id)) {
                (0, Some(tool)) => self.drop_on_tool(tool, dropped),
                _ => self.take_paths(dropped),
            }
        }
        self.sync_title(&ctx);
        self.shortcuts(&ctx);

        // the optional update check: off unless the user turned it on
        if self.settings.check_updates && self.persist && !self.update_started {
            self.update_started = true;
            self.update = update::start(&ctx);
        }
        let was_checking = self.update.checking();
        update::poll(&mut self.update, env!("CARGO_PKG_VERSION"));
        if was_checking && !self.update.checking() && self.update_manual {
            self.update_manual = false;
            self.message = self.update.describe();
        }

        let mut actions: Vec<Action> = Vec::new();
        self.draw_panels(ui, &mut actions);
        for a in actions {
            self.handle(a);
        }
    }

    fn on_exit(&mut self) {
        if self.persist {
            self.settings.save();
        }
    }
}

/// The two files to choose a tool from: the pair itself, or the one that exists twice when the other
/// path names nothing.
fn detect_pair<'a>(l: &'a str, r: &'a str) -> Option<(&'a str, &'a str)> {
    let (lp, rp) = (Path::new(l), Path::new(r));
    let gone = |p: &Path| !p.as_os_str().is_empty() && !p.exists();
    if lp.is_file() && rp.is_file() {
        Some((l, r))
    } else if lp.is_file() && gone(rp) {
        Some((l, l))
    } else if rp.is_file() && gone(lp) {
        Some((r, r))
    } else {
        None
    }
}

/// Groups the window with its installed shortcut on the Windows taskbar.
fn set_app_id() {
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
        }
        let id: Vec<u16> = APP_ID.encode_utf16().chain([0]).collect();
        // SAFETY: `id` is a NUL-terminated UTF-16 string that outlives the call.
        unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    }
}

fn main() -> eframe::Result {
    let cli = parse_args();
    let shot = cli.screenshot.is_some();
    set_app_id();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Diffwright File Compare")
        .with_app_id("diffwright")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([800.0, 520.0])
        .with_icon(icon::app_icon(256))
        .with_drag_and_drop(true);
    if shot {
        // a check runs in the background: never take focus, stay behind other windows
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            theme::load_fonts(&cc.egui_ctx);
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            Ok(Box::new(App::new(cli)))
        }),
    )
}
