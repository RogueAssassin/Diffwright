//! Keyboard shortcuts: what each command starts with, and the user's own choices (Options > Shortcuts).

use eframe::egui::{Key, Modifiers};
use std::collections::BTreeMap;

/// Command id to the user's keys, such as "Ctrl+Shift+S"; empty for no key.
pub type Custom = BTreeMap<String, String>;

/// Every command that can have a key: id, name and the keys it starts with.
pub const COMMANDS: &[(&str, &str, &[&str])] = &[
    ("new_text", "New text compare", &["Ctrl+N"]),
    ("new_folder", "New folder compare", &[]),
    ("open_files", "Open files", &["Ctrl+O"]),
    ("open_folders", "Open folders", &["Ctrl+Shift+O"]),
    ("save_left", "Save left", &["Ctrl+S"]),
    ("save_right", "Save right", &["Ctrl+Shift+S"]),
    ("reload", "Reload from disk", &["F5"]),
    ("close_tab", "Close tab", &["Ctrl+W"]),
    ("reopen", "Reopen closed tab", &["Ctrl+Shift+T"]),
    ("new_window", "New window", &[]),
    ("home", "Home", &[]),
    ("undo", "Undo", &["Ctrl+Z"]),
    ("redo", "Redo", &["Ctrl+Y", "Ctrl+Shift+Z"]),
    ("copy_right", "Copy to right", &["Alt+Right"]),
    ("copy_left", "Copy to left", &["Alt+Left"]),
    ("swap", "Swap sides", &[]),
    ("edit_mode", "Edit text", &[]),
    ("find", "Find", &["Ctrl+F"]),
    ("find_next", "Find next", &["F3"]),
    ("find_prev", "Find previous", &["Shift+F3"]),
    ("goto_line", "Go to line", &["Ctrl+G"]),
    ("next", "Next difference", &["F8", "Alt+Down"]),
    ("prev", "Previous difference", &["F7", "Alt+Up"]),
    ("diffs_only", "Differences only", &[]),
    ("sidebar", "Side bar", &["Ctrl+B"]),
    ("info", "Information panel", &[]),
    ("line_numbers", "Line numbers", &[]),
    ("log", "Log pane", &[]),
    ("full_screen", "Full screen", &["F11"]),
    ("larger", "Larger text", &["Ctrl+="]),
    ("smaller", "Smaller text", &["Ctrl+-"]),
    ("text_reset", "Normal text size", &["Ctrl+0"]),
    ("options", "Options", &[]),
];

pub fn parse(chord: &str) -> Option<(Modifiers, Key)> {
    let mut parts: Vec<&str> = chord.split('+').collect();
    let key = Key::from_name(parts.pop()?)?;
    let mut mods = Modifiers::NONE;
    for p in parts {
        mods = mods.plus(match p {
            "Ctrl" | "Cmd" => Modifiers::COMMAND,
            "Alt" => Modifiers::ALT,
            "Shift" => Modifiers::SHIFT,
            _ => return None,
        });
    }
    Some((mods, key))
}

pub fn format(mods: Modifiers, key: Key) -> String {
    let mut s = String::new();
    if mods.command || mods.ctrl {
        s.push_str("Ctrl+");
    }
    if mods.alt {
        s.push_str("Alt+");
    }
    if mods.shift {
        s.push_str("Shift+");
    }
    s.push_str(match key {
        Key::Equals => "=",
        Key::Minus => "-",
        _ => key.name(),
    });
    s
}

/// Why these keys cannot be a shortcut, if they cannot.
pub fn refused(mods: Modifiers, key: Key) -> Option<&'static str> {
    let function = (Key::F1 as u32..=Key::F35 as u32).contains(&(key as u32));
    if !function && !(mods.command || mods.ctrl || mods.alt) {
        return Some("Use Ctrl or Alt with it, so that typing is left alone. F1 to F35 work on their own.");
    }
    if (mods.command || mods.ctrl) && !mods.alt && matches!(key, Key::A | Key::C | Key::V | Key::X) {
        return Some("Those keys select, copy and paste in text boxes.");
    }
    None
}

/// The keys a command answers to now.
pub fn chords(id: &str, custom: &Custom) -> Vec<String> {
    match custom.get(id) {
        Some(c) if c.is_empty() => return Vec::new(),
        // an imported or hand-edited file must not bind keys that Options would refuse
        Some(c) if parse(c).is_some_and(|(m, k)| refused(m, k).is_none()) => return vec![c.clone()],
        _ => {}
    }
    COMMANDS.iter().find(|c| c.0 == id).map(|c| c.2.iter().map(|k| k.to_string()).collect()).unwrap_or_default()
}

/// How a menu shows a command's key.
pub fn label(id: &str, custom: &Custom) -> String {
    chords(id, custom).into_iter().next().unwrap_or_default()
}

/// A tooltip followed by the keys that run the command now, if it has any.
pub fn tip(what: &str, id: &str, custom: &Custom) -> String {
    let keys = chords(id, custom).join(" / ");
    if keys.is_empty() { what.to_string() } else { format!("{what} ({keys})") }
}

/// The name of another command already using `chord`.
pub fn used_by(chord: &str, custom: &Custom, except: &str) -> Option<&'static str> {
    let wanted = parse(chord)?;
    COMMANDS.iter().filter(|c| c.0 != except).find(|c| chords(c.0, custom).iter().any(|k| parse(k) == Some(wanted))).map(|c| c.1)
}

/// Every key and its command, those with more modifiers first: egui lets an extra Shift or Alt match a plainer form.
pub fn bindings(custom: &Custom) -> Vec<(Modifiers, Key, &'static str)> {
    let mut out: Vec<_> = COMMANDS.iter().flat_map(|c| chords(c.0, custom).into_iter().filter_map(|k| parse(&k)).map(|(m, k)| (m, k, c.0))).collect();
    out.sort_by_key(|(m, _, _)| std::cmp::Reverse(m.alt as u8 + m.shift as u8 + m.command as u8));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_read_back_and_never_clash() {
        let none = Custom::new();
        for (id, _, keys) in COMMANDS {
            for k in *keys {
                let (m, key) = parse(k).unwrap_or_else(|| panic!("{k}"));
                assert_eq!(format(m, key), *k);
                assert_eq!(used_by(k, &none, id), None, "{k}");
                assert!(refused(m, key).is_none(), "{k}");
            }
        }
    }

    #[test]
    fn own_keys_replace_the_defaults() {
        let mut custom = Custom::new();
        custom.insert("next".into(), "Ctrl+J".into());
        custom.insert("find".into(), String::new());
        custom.insert("undo".into(), "nonsense".into());
        assert_eq!(chords("next", &custom), ["Ctrl+J"]);
        assert!(chords("find", &custom).is_empty());
        assert_eq!(label("undo", &custom), "Ctrl+Z");
        assert_eq!(used_by("Ctrl+J", &custom, "prev"), Some("Next difference"));
        assert_eq!(used_by("F8", &custom, "prev"), None, "a replaced default is free");
        custom.insert("goto_line".into(), "J".into());
        custom.insert("save_left".into(), "Ctrl+C".into());
        assert_eq!(chords("goto_line", &custom), ["Ctrl+G"], "a plain letter is not taken from a file");
        assert_eq!(chords("save_left", &custom), ["Ctrl+S"]);
        assert_eq!(tip("Go", "next", &custom), "Go (Ctrl+J)");
        assert_eq!(tip("Go", "find", &custom), "Go");
        let order: Vec<_> = bindings(&custom).iter().map(|b| b.2).collect();
        assert!(order.iter().position(|i| *i == "open_folders") < order.iter().position(|i| *i == "open_files"));
        assert!(refused(Modifiers::NONE, Key::J).is_some());
        assert!(refused(Modifiers::COMMAND, Key::C).is_some());
        assert!(refused(Modifiers::NONE, Key::F9).is_none());
    }
}
