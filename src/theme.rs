//! The Graphite themes shared with Linewright, and how they style the window.

use eframe::egui::{self, Color32};

#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    pub background: Color32,
    pub foreground: Color32,
    pub line_highlight: Color32,
    pub indent_guide: Color32,
    pub chrome: Color32,
    pub chrome_text: Color32,
    pub tab_active: Color32,
    pub accent: Color32,
    pub warm: Color32,
    pub rail: Color32,
    pub sidebar: Color32,
    pub sidebar_text: Color32,
    pub popup: Color32,
    pub popup_selected: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Theme {
    pub fn new(dark: bool) -> Theme {
        if dark {
            Theme {
                dark,
                background: rgb(0x1e, 0x1f, 0x22),
                foreground: rgb(0xd5, 0xd7, 0xdb),
                line_highlight: rgb(0x26, 0x28, 0x2c),
                indent_guide: rgb(0x33, 0x35, 0x3a),
                chrome: rgb(0x2b, 0x2d, 0x30),
                chrome_text: rgb(0xa2, 0xa6, 0xad),
                tab_active: rgb(0x1e, 0x1f, 0x22),
                accent: rgb(0x5b, 0x9b, 0xf0),
                warm: rgb(0xd9, 0xa3, 0x43),
                rail: rgb(0x2b, 0x2d, 0x30),
                sidebar: rgb(0x25, 0x26, 0x2a),
                sidebar_text: rgb(0xc2, 0xc5, 0xcb),
                popup: rgb(0x2f, 0x31, 0x35),
                popup_selected: rgb(0x3f, 0x42, 0x48),
            }
        } else {
            Theme {
                dark,
                background: rgb(0xfb, 0xfb, 0xfc),
                foreground: rgb(0x24, 0x26, 0x2b),
                line_highlight: rgb(0xf0, 0xf1, 0xf3),
                indent_guide: rgb(0xe2, 0xe3, 0xe6),
                chrome: rgb(0xec, 0xec, 0xee),
                chrome_text: rgb(0x55, 0x58, 0x5f),
                tab_active: rgb(0xfb, 0xfb, 0xfc),
                accent: rgb(0x26, 0x68, 0xc5),
                warm: rgb(0x99, 0x66, 0x0a),
                rail: rgb(0xec, 0xec, 0xee),
                sidebar: rgb(0xf3, 0xf3, 0xf5),
                sidebar_text: rgb(0x34, 0x36, 0x3c),
                popup: rgb(0xff, 0xff, 0xff),
                popup_selected: rgb(0xdd, 0xe3, 0xec),
            }
        }
    }

    pub fn apply(&self, ctx: &egui::Context, font: f32) {
        let t = self;
        ctx.set_theme(if t.dark { egui::Theme::Dark } else { egui::Theme::Light });
        let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = t.background;
        v.window_fill = t.popup;
        v.window_stroke = egui::Stroke::new(1.0_f32, t.popup_selected);
        v.extreme_bg_color = if t.dark { t.rail } else { t.popup };
        v.faint_bg_color = t.line_highlight;
        v.selection.bg_fill = t.accent.gamma_multiply(0.28);
        v.selection.stroke = egui::Stroke::new(1.0_f32, t.accent);
        v.hyperlink_color = t.accent;
        v.window_corner_radius = egui::CornerRadius::same(10);
        v.menu_corner_radius = egui::CornerRadius::same(8);
        let shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(if t.dark { 110 } else { 45 }) };
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = egui::CornerRadius::same(6);
        }
        v.widgets.noninteractive.bg_fill = t.chrome;
        v.widgets.noninteractive.weak_bg_fill = t.chrome;
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, t.indent_guide);
        v.widgets.noninteractive.fg_stroke.color = t.foreground;
        v.widgets.inactive.bg_fill = t.popup_selected;
        v.widgets.inactive.weak_bg_fill = t.popup_selected.gamma_multiply(if t.dark { 0.55 } else { 0.7 });
        v.widgets.hovered.bg_fill = t.popup_selected;
        v.widgets.hovered.weak_bg_fill = t.popup_selected;
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, t.accent);
        v.widgets.open.weak_bg_fill = t.popup_selected;
        ctx.set_visuals(v);
        ctx.global_style_mut(|s| {
            use egui::{FontId, TextStyle};
            s.text_styles.insert(TextStyle::Body, FontId::proportional(font));
            s.text_styles.insert(TextStyle::Button, FontId::proportional(font));
            s.text_styles.insert(TextStyle::Heading, FontId::proportional(font * 1.6));
            s.text_styles.insert(TextStyle::Monospace, FontId::monospace(font));
            s.text_styles.insert(TextStyle::Small, FontId::proportional(font * 0.85));
            s.spacing.item_spacing = egui::Vec2::new(8.0, 5.0);
            s.spacing.button_padding = egui::Vec2::new(9.0, 3.0);
        });
    }
}

/// The Windows interface and code fonts, when present; egui's own fonts otherwise.
pub fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let try_font = |name: &str| std::fs::read(std::path::Path::new(&windir).join("Fonts").join(name)).ok();
    for (file, key, family, first) in [
        ("consola.ttf", "mono", egui::FontFamily::Monospace, true),
        ("segoeui.ttf", "ui", egui::FontFamily::Proportional, true),
        ("seguisym.ttf", "symbols", egui::FontFamily::Proportional, false),
    ] {
        if let Some(bytes) = try_font(file) {
            fonts.font_data.insert(key.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            let list = fonts.families.entry(family).or_default();
            if first {
                list.insert(0, key.into());
            } else {
                list.push(key.into());
            }
        }
    }
    // the same code font in bold, the same width so columns stay level; without it, the ordinary one
    let mut bold_list = fonts.families.get(&egui::FontFamily::Monospace).cloned().unwrap_or_default();
    if let Some(bytes) = try_font("consolab.ttf") {
        fonts.font_data.insert("mono-bold".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        bold_list.insert(0, "mono-bold".into());
    }
    fonts.families.insert(bold_mono(), bold_list);
    add_tab_widths(&mut fonts);
    ctx.set_fonts(fonts);
}

const TAB_WIDTHS: std::ops::RangeInclusive<usize> = 1..=16;

/// The code font for keywords.
pub fn bold_mono() -> egui::FontFamily {
    egui::FontFamily::Name("bold".into())
}

/// The code font that draws a tab `tab` spaces wide.
pub fn mono(tab: usize) -> egui::FontFamily {
    egui::FontFamily::Name(format!("tab{}", tab.clamp(*TAB_WIDTHS.start(), *TAB_WIDTHS.end())).into())
}

/// egui sets the tab width per font, so each width gets its own copy of the first code font.
fn add_tab_widths(fonts: &mut egui::FontDefinitions) {
    let list = fonts.families.get(&egui::FontFamily::Monospace).cloned().unwrap_or_default();
    let Some(data) = list.first().and_then(|k| fonts.font_data.get(k)).cloned() else { return };
    for n in TAB_WIDTHS {
        // the font file itself is shared between the copies, not duplicated
        let mut copy = (*data).clone();
        copy.tweak.tab_size = n as f32;
        let key = format!("mono-tab{n}");
        fonts.font_data.insert(key.clone(), std::sync::Arc::new(copy));
        let mut family = list.clone();
        family[0] = key;
        fonts.families.insert(mono(n), family);
    }
}
