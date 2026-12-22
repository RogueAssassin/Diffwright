//! Mods: small JSON files in the `mods` folder next to the settings that extend the program.
//!
//! A mod can map file extensions to a tool and a syntax colouring family, add colour themes, and add menu
//! commands that start another program on the two files being compared. Mods are data, never code: nothing is
//! loaded or executed from them except through this module, and commands are off until the user turns on
//! "Allow mods to start programs" in Options. A broken mod is listed with its error and otherwise ignored.

use crate::settings::config_dir;
use crate::syntax::Lang;
use crate::theme::Theme;
use eframe::egui::Color32;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_MOD_BYTES: u64 = 256 * 1024;
const MAX_MODS: usize = 64;

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct ModFile {
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub file_types: Vec<FileType>,
    pub themes: Vec<ThemeDef>,
    pub commands: Vec<CommandDef>,
}

/// Files with these extensions open in `tool` and are coloured as `syntax`. Either may be left out.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct FileType {
    pub extensions: Vec<String>,
    /// "text", "hex", "image" or "table"
    pub tool: Option<String>,
    /// "rust", "c-like", "python", "script", "json" or "plain"
    pub syntax: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct ThemeDef {
    pub name: String,
    /// The built-in theme the colours start from.
    pub dark: bool,
    /// Colour name to "#rrggbb". See `Theme` for the names.
    pub colors: BTreeMap<String, String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct CommandDef {
    pub title: String,
    pub program: String,
    /// Arguments; `{left}` and `{right}` become the two paths of the open comparison.
    pub args: Vec<String>,
}

pub struct Loaded {
    pub file: String,
    pub data: Result<ModFile, String>,
}

#[derive(Default)]
struct Registry {
    mods: Vec<Loaded>,
    disabled: Vec<String>,
}

static REG: Mutex<Registry> = Mutex::new(Registry { mods: Vec::new(), disabled: Vec::new() });

pub fn dir() -> Option<PathBuf> {
    Some(config_dir()?.join("mods"))
}

pub fn parse(text: &str) -> Result<ModFile, String> {
    let m: ModFile = serde_json::from_str(text).map_err(|e| format!("not a valid mod file: {e}"))?;
    if m.name.trim().is_empty() {
        return Err("the mod needs a \"name\"".into());
    }
    Ok(m)
}

fn read_dir(dir: &Path) -> Vec<Loaded> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
        .collect();
    files.sort();
    files.truncate(MAX_MODS);
    files
        .into_iter()
        .map(|path| {
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let data = match std::fs::metadata(&path) {
                Ok(m) if m.len() > MAX_MOD_BYTES => Err(format!("larger than {} KB", MAX_MOD_BYTES / 1024)),
                Ok(_) => std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| parse(&t)),
                Err(e) => Err(e.to_string()),
            };
            Loaded { file, data }
        })
        .collect()
}

/// Read the mods folder again.
pub fn reload() {
    let mods = dir().map(|d| read_dir(&d)).unwrap_or_default();
    REG.lock().unwrap().mods = mods;
}

pub fn set_disabled(list: &[String]) {
    REG.lock().unwrap().disabled = list.to_vec();
}

/// Mods as (file, mod name, description, enabled, error) for the Options page.
pub fn list() -> Vec<(String, String, String, bool, Option<String>)> {
    let r = REG.lock().unwrap();
    r.mods
        .iter()
        .map(|m| {
            let on = !r.disabled.contains(&m.file);
            match &m.data {
                Ok(d) => (m.file.clone(), d.name.clone(), summary(d), on, None),
                Err(e) => (m.file.clone(), m.file.clone(), String::new(), false, Some(e.clone())),
            }
        })
        .collect()
}

fn summary(d: &ModFile) -> String {
    let mut parts = Vec::new();
    let n: usize = d.file_types.iter().map(|f| f.extensions.len()).sum();
    if n > 0 {
        parts.push(format!("{n} file type{}", if n == 1 { "" } else { "s" }));
    }
    if !d.themes.is_empty() {
        parts.push(format!("{} theme{}", d.themes.len(), if d.themes.len() == 1 { "" } else { "s" }));
    }
    if !d.commands.is_empty() {
        parts.push(format!("{} command{}", d.commands.len(), if d.commands.len() == 1 { "" } else { "s" }));
    }
    let what = if parts.is_empty() { "nothing to add".to_string() } else { parts.join(", ") };
    if d.description.is_empty() { what } else { format!("{} ({what})", d.description) }
}

fn enabled<T>(f: impl Fn(&ModFile) -> Vec<T>) -> Vec<T> {
    let r = REG.lock().unwrap();
    r.mods.iter().filter(|m| !r.disabled.contains(&m.file)).filter_map(|m| m.data.as_ref().ok()).flat_map(f).collect()
}

fn ext_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn find_type(path: &str) -> Vec<FileType> {
    let ext = ext_of(path);
    if ext.is_empty() {
        return Vec::new();
    }
    enabled(|d| d.file_types.iter().filter(|f| f.extensions.iter().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&ext))).cloned().collect())
}

pub fn lang_name(s: &str) -> Option<Lang> {
    Some(match s.to_ascii_lowercase().as_str() {
        "rust" => Lang::Rust,
        "c-like" | "clike" | "c" => Lang::CLike,
        "python" => Lang::Python,
        "script" | "shell" | "toml" | "yaml" | "ini" => Lang::Script,
        "json" => Lang::Json,
        "plain" | "none" => Lang::Plain,
        _ => return None,
    })
}

/// The syntax a mod picks for this file, if any. The first enabled mod that names one wins.
pub fn syntax_for(path: &str) -> Option<Lang> {
    find_type(path).iter().find_map(|f| f.syntax.as_deref().and_then(lang_name))
}

/// The tool a mod picks for this file: "text", "hex" or "image".
pub fn tool_for(path: &str) -> Option<String> {
    find_type(path).into_iter().find_map(|f| f.tool.filter(|t| matches!(t.as_str(), "text" | "hex" | "image" | "table")))
}

pub fn themes() -> Vec<ThemeDef> {
    enabled(|d| d.themes.iter().filter(|t| !t.name.trim().is_empty()).cloned().collect())
}

pub fn theme_named(name: &str) -> Option<ThemeDef> {
    themes().into_iter().find(|t| t.name == name)
}

pub fn commands() -> Vec<CommandDef> {
    enabled(|d| d.commands.iter().filter(|c| !c.title.trim().is_empty() && !c.program.trim().is_empty()).cloned().collect())
}

pub fn parse_color(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

impl Theme {
    /// The built-in theme with the colours a mod theme names laid over it. Unknown names and bad colours are skipped.
    pub fn from_def(def: &ThemeDef) -> Theme {
        let mut t = Theme::new(def.dark);
        for (k, v) in &def.colors {
            let Some(c) = parse_color(v) else { continue };
            match k.as_str() {
                "background" => t.background = c,
                "foreground" => t.foreground = c,
                "line_highlight" => t.line_highlight = c,
                "indent_guide" => t.indent_guide = c,
                "chrome" => t.chrome = c,
                "chrome_text" => t.chrome_text = c,
                "tab_active" => t.tab_active = c,
                "accent" => t.accent = c,
                "warm" => t.warm = c,
                "rail" => t.rail = c,
                "sidebar" => t.sidebar = c,
                "sidebar_text" => t.sidebar_text = c,
                "popup" => t.popup = c,
                "popup_selected" => t.popup_selected = c,
                _ => {}
            }
        }
        t
    }
}

/// Start a command's program on the two paths. No shell is involved: the program and each argument are passed as
/// they are, with `{left}` and `{right}` replaced.
pub fn run_command(c: &CommandDef, left: &str, right: &str) -> Result<(), String> {
    let args: Vec<String> = c.args.iter().map(|a| a.replace("{left}", left).replace("{right}", right)).collect();
    std::process::Command::new(c.program.trim()).args(args).spawn().map(|_| ()).map_err(|e| format!("could not start {}: {e}", c.program))
}

/// Show a folder in the system file manager.
pub fn open_folder(dir: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(dir).spawn();
}

/// Write a small example mod the first time, so the folder is not empty and the format is visible.
pub fn write_example(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let p = dir.join("example.json");
    if !p.exists() {
        std::fs::write(&p, EXAMPLE)?;
    }
    Ok(p)
}

const EXAMPLE: &str = r##"{
  "name": "Example mod",
  "version": "1",
  "author": "you",
  "description": "Shows the mod format; edit it or copy it",
  "file_types": [
    { "extensions": ["csproj", "props", "targets"], "tool": "text", "syntax": "script" },
    { "extensions": ["lock"], "syntax": "json" }
  ],
  "themes": [
    {
      "name": "Midnight",
      "dark": true,
      "colors": { "background": "#10131a", "accent": "#7aa2f7", "chrome": "#171b24" }
    }
  ],
  "commands": []
}
"##;

#[cfg(test)]
mod tests {
    use super::*;

    fn install(json: &str) {
        let mut r = REG.lock().unwrap();
        r.mods = vec![Loaded { file: "t.json".into(), data: parse(json) }];
        r.disabled.clear();
    }

    // The registry is global, so the checks that use it share one test.
    #[test]
    fn mods_apply_and_can_be_switched_off() {
        install(r##"{"name":"T","file_types":[{"extensions":[".CSPROJ","props"],"tool":"text","syntax":"script"},{"extensions":["bin2"],"tool":"bogus"}],
                    "themes":[{"name":"Mid","dark":true,"colors":{"accent":"#102030","nope":"#ffffff","chrome":"red"}}],
                    "commands":[{"title":"Open","program":"x","args":["{left}"]},{"title":"","program":"y"}]}"##);
        assert_eq!(syntax_for(r"C:\a\App.csproj"), Some(Lang::Script));
        assert_eq!(tool_for("a/b.props").as_deref(), Some("text"));
        assert_eq!(tool_for("a.bin2"), None, "an unknown tool name is ignored");
        assert_eq!(syntax_for("noext"), None);
        assert_eq!(commands().len(), 1, "a command needs a title and a program");
        let t = Theme::from_def(&theme_named("Mid").unwrap());
        assert_eq!(t.accent, Color32::from_rgb(0x10, 0x20, 0x30));
        assert_eq!(t.chrome, Theme::new(true).chrome, "a bad colour leaves the built-in one");
        set_disabled(&["t.json".to_string()]);
        assert_eq!(syntax_for("a.csproj"), None);
        assert!(themes().is_empty());
        assert!(!list()[0].3);
        set_disabled(&[]);
        REG.lock().unwrap().mods.clear();
    }

    #[test]
    fn bad_mods_are_reported() {
        assert!(parse("{").is_err());
        assert!(parse(r#"{"version":"1"}"#).unwrap_err().contains("name"));
        assert!(parse(example_text()).is_ok());
    }

    fn example_text() -> &'static str {
        EXAMPLE
    }

    #[test]
    fn colours_parse() {
        assert_eq!(parse_color("#ff0080"), Some(Color32::from_rgb(255, 0, 128)));
        assert_eq!(parse_color("ff0080"), None);
        assert_eq!(parse_color("#ff00"), None);
        assert_eq!(parse_color("#gg0080"), None);
    }

    #[test]
    fn args_are_substituted_without_a_shell() {
        let c = CommandDef { title: "t".into(), program: "definitely-not-a-program-xyz".into(), args: vec!["{left}".into()] };
        assert!(run_command(&c, "a b", "c").is_err());
    }
}
