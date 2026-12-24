//! The user's own colours (Options > Colors), laid over the built-in Dark and Light themes.

use crate::theme::Theme;
use crate::util::Palette;
use eframe::egui::Color32;
use std::collections::BTreeMap;

/// "dark.changed_bg" or "light.chrome" to "#rrggbb".
pub type Custom = BTreeMap<String, String>;

pub const COMPARISON: &[(&str, &str)] = &[
    ("changed_bg", "Changed line"),
    ("changed_text", "Changed characters"),
    ("changed_strong", "Changed cell or byte"),
    ("changed_band", "Change marker"),
    ("left_only_bg", "Left-only line"),
    ("left_band", "Left-only marker"),
    ("right_only_bg", "Right-only line"),
    ("right_band", "Right-only marker"),
    ("minor_bg", "Minor difference line"),
    ("filler_bg", "Missing line"),
    ("hatch", "Missing line stripes"),
    ("arrow", "Copy arrows"),
    ("gutter", "Line numbers"),
    ("muted", "Faded text"),
    ("current_outline", "Current difference outline"),
];

pub const INTERFACE: &[(&str, &str)] = &[
    ("background", "Background"),
    ("foreground", "Text"),
    ("chrome", "Menus and toolbars"),
    ("chrome_text", "Secondary text"),
    ("sidebar", "Side bar"),
    ("sidebar_text", "Side bar text"),
    ("popup", "Windows and menus"),
    ("popup_selected", "Buttons and selection"),
    ("accent", "Accent"),
    ("warm", "Warnings"),
    ("line_highlight", "Alternate rows"),
    ("indent_guide", "Divider lines"),
];

pub fn palette_field<'a>(p: &'a mut Palette, key: &str) -> Option<&'a mut Color32> {
    Some(match key {
        "changed_bg" => &mut p.changed_bg,
        "changed_strong" => &mut p.changed_strong,
        "changed_text" => &mut p.changed_text,
        "changed_band" => &mut p.changed_band,
        "left_only_bg" => &mut p.left_only_bg,
        "left_band" => &mut p.left_band,
        "right_only_bg" => &mut p.right_only_bg,
        "right_band" => &mut p.right_band,
        "minor_bg" => &mut p.minor_bg,
        "filler_bg" => &mut p.filler_bg,
        "hatch" => &mut p.hatch,
        "arrow" => &mut p.arrow,
        "gutter" => &mut p.gutter,
        "muted" => &mut p.muted,
        "current_outline" => &mut p.current_outline,
        "accent" => &mut p.accent,
        _ => return None,
    })
}

pub fn theme_field<'a>(t: &'a mut Theme, key: &str) -> Option<&'a mut Color32> {
    Some(match key {
        "background" => &mut t.background,
        "foreground" => &mut t.foreground,
        "chrome" => &mut t.chrome,
        "chrome_text" => &mut t.chrome_text,
        "sidebar" => &mut t.sidebar,
        "sidebar_text" => &mut t.sidebar_text,
        "popup" => &mut t.popup,
        "popup_selected" => &mut t.popup_selected,
        "accent" => &mut t.accent,
        "warm" => &mut t.warm,
        "line_highlight" => &mut t.line_highlight,
        "indent_guide" => &mut t.indent_guide,
        _ => return None,
    })
}

pub fn full_key(dark: bool, key: &str) -> String {
    format!("{}.{key}", if dark { "dark" } else { "light" })
}

pub fn to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn from_hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn chosen(custom: &Custom, dark: bool, key: &str) -> Option<Color32> {
    custom.get(&full_key(dark, key)).and_then(|v| from_hex(v))
}

pub fn palette(dark: bool, custom: &Custom) -> Palette {
    let mut p = crate::util::palette(dark);
    for key in COMPARISON.iter().map(|c| c.0).chain(["accent"]) {
        if let (Some(c), Some(field)) = (chosen(custom, dark, key), palette_field(&mut p, key)) {
            *field = c;
        }
    }
    p
}

/// A built-in theme with the chosen interface colours. Mod themes keep their own.
pub fn theme(dark: bool, custom: &Custom) -> Theme {
    let mut t = Theme::new(dark);
    for (key, _) in INTERFACE {
        if let (Some(c), Some(field)) = (chosen(custom, dark, key), theme_field(&mut t, key)) {
            *field = c;
        }
    }
    // these two follow the colours they match in the built-in themes
    t.tab_active = t.background;
    t.rail = t.chrome;
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_colours_apply_to_their_own_theme_only() {
        let mut custom = Custom::new();
        custom.insert("dark.changed_bg".into(), "#010203".into());
        custom.insert("dark.background".into(), "#0a0b0c".into());
        custom.insert("light.changed_bg".into(), "not a colour".into());
        assert_eq!(to_hex(palette(true, &custom).changed_bg), "#010203");
        assert_eq!(palette(false, &custom).changed_bg, crate::util::palette(false).changed_bg);
        let t = theme(true, &custom);
        assert_eq!((to_hex(t.background), to_hex(t.tab_active)), ("#0a0b0c".into(), "#0a0b0c".into()));
        for (key, _) in COMPARISON {
            assert!(palette_field(&mut crate::util::palette(true), key).is_some(), "{key}");
        }
        for (key, _) in INTERFACE {
            assert!(theme_field(&mut Theme::new(true), key).is_some(), "{key}");
        }
    }
}
