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

/// Which actions ask before they run (Options > Confirmations).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Confirm {
    /// Deleting from Folder Compare.
    pub delete: bool,
    /// Copying over something that exists, in Folder Compare.
    pub overwrite: bool,
    pub sync: bool,
    pub merge: bool,
    /// Forgetting saved sessions.
    pub forget: bool,
}

impl Default for Confirm {
    fn default() -> Self {
        Self { delete: true, overwrite: true, sync: true, merge: true, forget: true }
    }
}

/// What is kept before files are changed (Options > Backups).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Backups {
    /// The old version of a file saved over by an editor or a merge.
    pub saves: bool,
    /// What Folder Compare copies over or deletes.
    pub folders: bool,
    /// How "Keep backups" starts out in a new Folder Sync.
    pub sync: bool,
    /// Where they go; empty for "backups" in the settings folder.
    pub dir: String,
}

impl Default for Backups {
    fn default() -> Self {
        Self { saves: false, folders: false, sync: true, dir: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    pub font_size: f32,
    pub ignore_case: bool,
    pub minor_edge_ws: bool,
    pub ignore_all_ws: bool,
    pub minor_blank_lines: bool,
    pub patience: bool,
    pub show_line_numbers: bool,
    pub ignore_minor: bool,
    pub context_lines: usize,
    pub folder: crate::foldercmp::FolderOpts,
    pub recent: Vec<Recent>,
    pub sessions: Vec<Session>,
    /// The icon rail and side bar. Off to start with, so that comparisons get the whole width.
    pub side_bar: bool,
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
    /// A line inserted while editing starts with the indent of the line above.
    pub auto_indent: bool,
    /// The status bar says how many lines the Diffs and Same views hide.
    pub filtered_counts: bool,
    /// Tool, syntax and tab width per file type (Options > File Formats).
    pub formats: Vec<crate::formats::FileFormat>,
    pub confirm: Confirm,
    pub backups: Backups,
    /// Keys chosen in Options > Shortcuts.
    pub keys: crate::keys::Custom,
    /// Colours chosen in Options > Colors.
    pub colors: crate::colors::Custom,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dark: true,
            font_size: 14.0,
            ignore_case: false,
            minor_edge_ws: true,
            ignore_all_ws: false,
            minor_blank_lines: true,
            patience: false,
            show_line_numbers: true,
            ignore_minor: false,
            context_lines: 2,
            folder: Default::default(),
            recent: Vec::new(),
            sessions: Vec::new(),
            side_bar: false,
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
            auto_indent: true,
            filtered_counts: true,
            formats: Vec::new(),
            confirm: Confirm::default(),
            backups: Backups::default(),
            keys: Default::default(),
            colors: Default::default(),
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

    /// Writes the settings to a file the user picked. The list of opened files is left out.
    pub fn export_to(&self, path: &std::path::Path) -> Result<(), String> {
        let mut out = self.clone();
        out.recent.clear();
        let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// Reads an exported file. A file is never able to switch on starting programs or going online:
    /// those two keep their current value, as do the confirmations, the backup choices and the list of opened files.
    pub fn import_from(&self, path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if value.get("font_size").is_none() || value.get("dark").is_none() {
            return Err("not a Diffwright settings file".into());
        }
        let mut new: Self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        new.font_size = new.font_size.clamp(10.0, 24.0);
        new.allow_mod_programs = self.allow_mod_programs;
        new.check_updates = self.check_updates;
        new.confirm = self.confirm;
        new.backups = self.backups.clone();
        new.recent = self.recent.clone();
        Ok(new)
    }

    /// Factory settings, keeping saved sessions and the list of opened files.
    pub fn restored(&self) -> Self {
        Self { sessions: self.sessions.clone(), recent: self.recent.clone(), ..Self::default() }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_import_and_restore() {
        let dir = std::env::temp_dir().join(format!("diffwright-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.json");
        let recent = Recent { kind: "text".into(), left: "a".into(), right: "b".into(), ..Default::default() };
        let theirs = Settings { font_size: 18.0, allow_mod_programs: true, check_updates: true, recent: vec![recent.clone()], confirm: Confirm { delete: false, ..Default::default() }, backups: Backups { sync: false, dir: "/elsewhere".into(), ..Default::default() }, ..Default::default() };
        theirs.export_to(&file).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("\"left\""));

        let mine = Settings { recent: vec![recent], ..Default::default() };
        let got = mine.import_from(&file).unwrap();
        assert_eq!(got.font_size, 18.0);
        assert!(!got.allow_mod_programs && !got.check_updates);
        assert!(got.confirm.delete, "a file cannot switch a confirmation off");
        assert_eq!(got.backups, Backups::default(), "a file cannot change what is backed up, or where");
        assert_eq!(got.recent.len(), 1);
        assert_eq!(got.restored().font_size, 14.0);
        assert_eq!(got.restored().recent.len(), 1);

        std::fs::write(&file, "{\"name\": \"other\"}").unwrap();
        assert!(mine.import_from(&file).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
