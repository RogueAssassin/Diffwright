//! File formats the user sets up: which tool, syntax colouring and tab width files of a type get.
//!
//! A format set here wins over a mod, and a mod wins over the built-in choice.

use crate::{mods, syntax::Lang};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

pub const DEFAULT_TAB: usize = 4;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FileFormat {
    /// Extensions separated by commas or spaces, such as "cs, csproj".
    pub extensions: String,
    /// "text", "hex", "image", "table", "version", "media" or "registry"; empty chooses automatically.
    pub tool: String,
    /// A name `mods::lang_name` knows; empty chooses automatically.
    pub syntax: String,
    /// Columns a tab takes; 0 means the usual 4.
    pub tab_width: usize,
}

impl FileFormat {
    fn matches(&self, ext: &str) -> bool {
        self.extensions
            .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .map(|e| e.trim_start_matches('*').trim_start_matches('.'))
            .any(|e| !e.is_empty() && e.eq_ignore_ascii_case(ext))
    }
}

static FORMATS: Mutex<Vec<FileFormat>> = Mutex::new(Vec::new());

pub fn set(list: &[FileFormat]) {
    *FORMATS.lock().unwrap() = list.to_vec();
}

/// The first format listing this file's extension.
fn find(path: &str) -> Option<FileFormat> {
    let ext = Path::new(path).extension()?.to_string_lossy().into_owned();
    FORMATS.lock().unwrap().iter().find(|f| f.matches(&ext)).cloned()
}

pub fn tool_for(path: &str) -> Option<String> {
    find(path).map(|f| f.tool).filter(|t| !t.is_empty()).or_else(|| mods::tool_for(path))
}

/// The syntax chosen by a format or a mod, if either names one.
pub fn syntax_for(path: &str) -> Option<Lang> {
    find(path).and_then(|f| mods::lang_name(&f.syntax)).or_else(|| mods::syntax_for(path))
}

pub fn tab_width(path: &str) -> usize {
    match find(path).map_or(0, |f| f.tab_width) {
        0 => DEFAULT_TAB,
        n => n.min(16),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_match_extensions_and_set_tool_syntax_and_tabs() {
        set(&[FileFormat { extensions: "*.dwfmt, .dwf2".into(), tool: "hex".into(), syntax: "json".into(), tab_width: 2 }]);
        assert_eq!(tool_for("a/b.DWFMT").as_deref(), Some("hex"));
        assert_eq!(syntax_for("x.dwf2"), Some(Lang::Json));
        assert_eq!(tab_width("x.dwf2"), 2);
        assert_eq!(tab_width("x.other"), DEFAULT_TAB);
        assert_eq!(tool_for("noext"), None);
        set(&[]);
        assert_eq!(syntax_for("x.dwf2"), None);
    }
}
