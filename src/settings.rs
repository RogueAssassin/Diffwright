//! Saved preferences and the list of recent comparisons.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A comparison the user saved under a name, to open again from the Sessions menu.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Session {
    pub name: String,
    pub recent: Recent,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Recent {
    pub kind: String,
    pub left: String,
    pub right: String,
    #[serde(default)]
    pub base: String,
    /// When it was opened, in seconds since 1970; 0 for entries saved before this was kept.
    #[serde(default)]
    pub when: u64,
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    pub font_size: f32,
    pub ignore_case: bool,
    pub ignore_edge_ws: bool,
    pub ignore_all_ws: bool,
    pub ignore_blank_lines: bool,
    pub patience: bool,
    pub show_line_numbers: bool,
    pub ignore_unimportant: bool,
    pub context_lines: usize,
    pub folder: crate::foldercmp::FolderOpts,
    pub recent: Vec<Recent>,
    pub sessions: Vec<Session>,
    pub show_sidebar: bool,
    pub show_info: bool,
    /// Ask GitHub for a newer release when the program starts. Off by default: it is the only network use.
    pub check_updates: bool,
    /// Keep a list of the comparisons opened (the Auto-saved group on Home, Open Recent).
    pub record_recent: bool,
    pub recent_limit: usize,
    /// The log under folder comparisons.
    pub show_log: bool,
    /// New text comparisons start with syntax colours / with spaces and tabs shown.
    pub syntax_default: bool,
    pub show_ws_default: bool,
    pub show_home_keys: bool,
    /// Mod files (by file name) that are switched off.
    pub mods_disabled: Vec<String>,
    /// Mods may add menu commands that start other programs. Off until the user turns it on.
    pub allow_mod_programs: bool,
    /// Name of the colour theme from a mod, or empty for the built-in Dark/Light.
    pub theme_mod: String,
    pub table: crate::table::TableOpts,
    /// .csv, .tsv and similar files open in Table Compare instead of Text Compare.
    pub table_for_csv: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            font_size: 14.0,
            ignore_case: false,
            ignore_edge_ws: false,
            ignore_all_ws: false,
            ignore_blank_lines: false,
            patience: false,
            show_line_numbers: true,
            ignore_unimportant: true,
            context_lines: 2,
            folder: Default::default(),
            recent: Vec::new(),
            sessions: Vec::new(),
            show_sidebar: true,
            show_info: true,
            check_updates: false,
            record_recent: true,
            recent_limit: 12,
            show_log: true,
            syntax_default: true,
            show_ws_default: false,
            show_home_keys: true,
            mods_disabled: Vec::new(),
            allow_mod_programs: false,
            theme_mod: String::new(),
            table: Default::default(),
            table_for_csv: true,
        }
    }
}

/// The folder settings are kept in: %APPDATA%\Diffwright on Windows, ~/Library/Application Support/Diffwright
/// on macOS, ~/.config/diffwright on Linux.
pub fn config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    if let Some(h) = std::env::var_os("HOME") {
        return Some(PathBuf::from(h).join("Library/Application Support/Diffwright"));
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join(if cfg!(windows) { "Diffwright" } else { "diffwright" }))
}

fn config_path() -> Option<PathBuf> {
    Some(config_dir()?.join("settings.json"))
}
impl Settings {
    pub fn load() -> Self {
        config_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = config_path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, s);
        }
    }

    pub fn push_recent(&mut self, mut r: Recent) {
        if !self.record_recent {
            return;
        }
        r.when = now_secs();
        self.recent
            .retain(|x| !(x.kind == r.kind && x.left == r.left && x.right == r.right && x.base == r.base));
        self.recent.insert(0, r);
        self.recent.truncate(self.recent_limit.clamp(1, 100));
    }
}
