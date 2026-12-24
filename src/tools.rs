//! Every kind of session the program offers, in the order the Home page shows them.
//!
//! A tool with a `kind` can be opened today. One without is listed so the Home page, the Options window and
//! the menus already have a place for it; opening it says which stage of the work brings it.

use crate::Kind;
use eframe::egui::Color32;

#[derive(Clone, Copy, Debug)]
pub struct Tool {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub abbr: &'static str,
    pub color: Color32,
    /// What opens it; None while it is still to come.
    pub kind: Option<Kind>,
    /// For tools still to come: where they are in the plan.
    pub planned: &'static str,
}

const fn c(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const TOOLS: [Tool; 12] = [
    Tool { id: "folder", title: "Folder Compare", desc: "Two folder trees; copy, delete and open differences", abbr: "DIR", color: c(0x86, 0x64, 0x1c), kind: Some(Kind::Folder), planned: "" },
    Tool { id: "folder_merge", title: "Folder Merge", desc: "Merge two folders against a common ancestor", abbr: "DM", color: c(0x9a, 0x6a, 0x2a), kind: Some(Kind::FolderMerge), planned: "" },
    Tool { id: "folder_sync", title: "Folder Sync", desc: "Bring two folders in line: update both, mirror or one way", abbr: "SYN", color: c(0x2f, 0x7f, 0xa5), kind: Some(Kind::Sync), planned: "" },
    Tool { id: "text", title: "Text Compare", desc: "Side-by-side lines, in-line highlights, copy and edit", abbr: "TXT", color: c(0x2f, 0x6f, 0xb5), kind: Some(Kind::Text), planned: "" },
    Tool { id: "merge", title: "Text Merge", desc: "Two edits of one original, with conflicts to resolve", abbr: "3W", color: c(0x3b, 0x7a, 0x45), kind: Some(Kind::Merge), planned: "" },
    Tool { id: "text_edit", title: "Text Edit", desc: "Open and edit one text file with the same colours and search", abbr: "EDT", color: c(0xb0, 0x5a, 0x2f), kind: Some(Kind::Edit), planned: "" },
    Tool { id: "hex", title: "Hex Compare", desc: "The exact bytes that differ in any file", abbr: "HEX", color: c(0x74, 0x50, 0xb8), kind: Some(Kind::Hex), planned: "" },
    Tool { id: "media", title: "Media Compare", desc: "Tags and properties of audio files, size and format of pictures", abbr: "MED", color: c(0xb0, 0x4a, 0x7a), kind: Some(Kind::Media), planned: "" },
    Tool { id: "image", title: "Picture Compare", desc: "Side by side, difference map and overlay", abbr: "PIC", color: c(0x12, 0x78, 0x72), kind: Some(Kind::Image), planned: "" },
    Tool { id: "registry", title: "Registry Compare", desc: "Two .reg files or, on Windows, registry keys, value by value", abbr: "REG", color: c(0x3a, 0x8f, 0x9a), kind: Some(Kind::Registry), planned: "" },
    Tool { id: "table", title: "Table Compare", desc: "CSV and other delimited tables, cell by cell", abbr: "TBL", color: c(0x6a, 0x5f, 0xa8), kind: Some(Kind::Table), planned: "" },
    Tool { id: "version", title: "Version Compare", desc: "Version information inside programs and libraries", abbr: "VER", color: c(0x5b, 0x66, 0x86), kind: Some(Kind::Version), planned: "" },
];

pub fn by_id(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}

pub fn by_kind(kind: Kind) -> &'static Tool {
    TOOLS.iter().find(|t| t.kind == Some(kind)).expect("every kind has a tool")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_listed_once_and_ids_are_unique() {
        for k in [Kind::Text, Kind::Folder, Kind::Hex, Kind::Image, Kind::Merge, Kind::Table, Kind::Edit, Kind::Sync, Kind::FolderMerge, Kind::Version, Kind::Media, Kind::Registry] {
            assert_eq!(TOOLS.iter().filter(|t| t.kind == Some(k)).count(), 1, "{k:?}");
        }
        for (i, t) in TOOLS.iter().enumerate() {
            assert!(TOOLS.iter().skip(i + 1).all(|o| o.id != t.id), "{}", t.id);
            assert_eq!(t.kind.is_none(), !t.planned.is_empty(), "{} needs a plan note exactly when it has no kind", t.id);
        }
    }
}
