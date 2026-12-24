//! The window's own drawn pieces: the icon strip, sidebar rows, comparison badges and pills.

use crate::settings::Recent;
use crate::theme::Theme;
use crate::tools::Tool;
use crate::{Action, Env, Kind};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub const RAIL_W: f32 = 44.0;
pub const TAB_H: f32 = 34.0;
const ROW_H: f32 = 24.0;

fn kind_badge(kind: Option<Kind>) -> (&'static str, Color32) {
    let rgb = Color32::from_rgb;
    match kind {
        Some(Kind::Text) => ("TXT", rgb(0x2f, 0x6f, 0xb5)),
        Some(Kind::Folder) => ("DIR", rgb(0x86, 0x64, 0x1c)),
        Some(Kind::Hex) => ("HEX", rgb(0x74, 0x50, 0xb8)),
        Some(Kind::Image) => ("PIC", rgb(0x12, 0x78, 0x72)),
        Some(Kind::Merge) => ("3W", rgb(0x3b, 0x7a, 0x45)),
        Some(Kind::Table) => ("TBL", rgb(0x6a, 0x5f, 0xa8)),
        Some(Kind::Edit) => ("EDT", rgb(0xb0, 0x5a, 0x2f)),
        Some(Kind::Sync) => ("SYN", rgb(0x2f, 0x7f, 0xa5)),
        Some(Kind::FolderMerge) => ("DM", rgb(0x9a, 0x6a, 0x2a)),
        Some(Kind::Version) => ("VER", rgb(0x4a, 0x54, 0x6a)),
        Some(Kind::Media) => ("MED", rgb(0xb0, 0x4a, 0x7a)),
        Some(Kind::Registry) => ("REG", rgb(0x3a, 0x8f, 0x9a)),
        None => ("DW", rgb(0x5b, 0x66, 0x86)),
    }
}

/// Draws the badge for a comparison with its left edge at `left`; it is 26 wide.
pub fn badge(p: &egui::Painter, left: Pos2, kind: Option<Kind>) {
    let (label, color) = kind_badge(kind);
    let r = Rect::from_min_size(left - Vec2::new(0.0, 7.5), Vec2::new(26.0, 15.0));
    p.rect_filled(r, 4.0, color);
    p.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(9.5), Color32::WHITE);
}

pub fn heading(ui: &mut egui::Ui, text: &str, t: &Theme) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(12.0).color(t.chrome_text).strong()).truncate());
}

/// Rounded label that can be clicked.
pub fn pill(ui: &mut egui::Ui, text: &str, fill: Color32, color: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(12.0), color);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(16.0, 2.0), Sense::click());
    ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    resp
}

/// A toolbar button: a symbol above a short label. `active` marks a mode that is switched on.
pub fn tool_button(ui: &mut egui::Ui, icon: &str, label: &str, active: bool, enabled: bool) -> egui::Response {
    let label_w = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.0), Color32::WHITE).size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new((label_w + 12.0).max(54.0), 46.0), Sense::click());
    let v = ui.visuals();
    let fill = if active {
        v.selection.bg_fill.gamma_multiply(0.7)
    } else if resp.hovered() && enabled {
        v.widgets.hovered.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let color = if enabled { v.text_color() } else { v.weak_text_color() };
    let p = ui.painter();
    p.rect_filled(rect, 4.0, fill);
    p.text(Pos2::new(rect.center().x, rect.top() + 15.0), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), color);
    p.text(Pos2::new(rect.center().x, rect.bottom() - 10.0), Align2::CENTER_CENTER, label, FontId::proportional(11.0), color);
    if enabled { resp } else { resp.on_hover_cursor(egui::CursorIcon::NotAllowed) }
}

/// One line with a badge: an open comparison, or a way to start one.
pub fn row(ui: &mut egui::Ui, t: &Theme, kind: Option<Kind>, name: &str, selected: bool, unsaved: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if selected {
        p.rect_filled(rect, 6.0, t.accent.gamma_multiply(0.16));
    } else if resp.hovered() || resp.has_focus() {
        p.rect_filled(rect, 6.0, t.popup_selected.gamma_multiply(0.5));
    }
    if resp.has_focus() {
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, t.accent), StrokeKind::Inside);
    }
    let y = rect.center().y;
    badge(&p, Pos2::new(rect.left() + 6.0, y), kind);
    let color = if selected { t.foreground } else { t.sidebar_text };
    let shown = p.text(Pos2::new(rect.left() + 40.0, y), Align2::LEFT_CENTER, name, FontId::proportional(13.0), color);
    if unsaved {
        p.text(Pos2::new(shown.right() + 4.0, y), Align2::LEFT_CENTER, "*", FontId::proportional(14.0), t.warm);
    }
    resp
}

#[derive(Clone, Copy)]
pub enum Icon {
    Compare,
    Info,
    Home,
}

/// One button of the icon strip.
pub fn rail_button(ui: &mut egui::Ui, t: &Theme, icon: Icon, tip: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(RAIL_W, 38.0), Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(Rect::from_min_size(rect.min + Vec2::new(0.0, 7.0), Vec2::new(3.0, 24.0)), 2.0, t.accent);
    }
    let color = if on {
        t.accent
    } else if resp.hovered() || resp.has_focus() {
        t.foreground
    } else {
        t.chrome_text
    };
    let s = Stroke::new(1.6_f32, color);
    let c = rect.center();
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let path = |points: &[(f32, f32)]| {
        for w in points.windows(2) {
            p.line_segment([at(w[0].0, w[0].1), at(w[1].0, w[1].1)], s);
        }
    };
    match icon {
        Icon::Compare => {
            // two pages side by side
            path(&[(-9.0, -8.0), (-2.0, -8.0), (-2.0, 8.0), (-9.0, 8.0), (-9.0, -8.0)]);
            path(&[(2.0, -8.0), (9.0, -8.0), (9.0, 8.0), (2.0, 8.0), (2.0, -8.0)]);
        }
        Icon::Info => {
            p.circle_stroke(c, 9.0, s);
            path(&[(0.0, -1.0), (0.0, 5.0)]);
            p.circle_filled(at(0.0, -4.5), 1.3, color);
        }
        Icon::Home => {
            path(&[(-9.0, -1.0), (0.0, -9.0), (9.0, -1.0)]);
            path(&[(-6.0, -3.0), (-6.0, 8.0), (6.0, 8.0), (6.0, -3.0)]);
        }
    }
    resp.on_hover_text(tip).clicked()
}

/// A launcher tile on the Home page: a coloured square with two small pages, the abbreviation and the name.
pub fn tool_tile(ui: &mut egui::Ui, t: &Theme, tool: &Tool, selected: bool) -> egui::Response {
    let ready = tool.kind.is_some();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(150.0, 104.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 8.0, t.accent.gamma_multiply(0.16));
    } else if resp.hovered() {
        p.rect_filled(rect, 8.0, t.popup_selected.gamma_multiply(0.5));
    }
    let icon = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 36.0), Vec2::splat(52.0));
    p.rect_filled(icon, 10.0, if ready { tool.color } else { tool.color.gamma_multiply(0.45) });
    let page = Color32::from_white_alpha(if ready { 210 } else { 110 });
    p.rect_filled(Rect::from_min_size(icon.min + Vec2::new(9.0, 8.0), Vec2::new(15.0, 20.0)), 2.0, page);
    p.rect_filled(Rect::from_min_size(icon.min + Vec2::new(28.0, 8.0), Vec2::new(15.0, 20.0)), 2.0, page);
    p.text(Pos2::new(icon.center().x, icon.bottom() - 9.0), Align2::CENTER_CENTER, tool.abbr, FontId::proportional(11.5), Color32::WHITE);
    p.text(Pos2::new(rect.center().x, rect.top() + 78.0), Align2::CENTER_CENTER, tool.title, FontId::proportional(13.0), if ready { t.foreground } else { t.chrome_text });
    if !ready {
        p.text(Pos2::new(rect.center().x, rect.top() + 94.0), Align2::CENTER_CENTER, "Planned", FontId::proportional(10.5), t.chrome_text);
    }
    resp
}

/// The Home and Sessions buttons that start every tool's toolbar. `current` is what the tab has open, so it can be saved.
pub fn session_buttons(ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>, current: Option<Recent>) {
    if tool_button(ui, "⌂", "Home", false, true).on_hover_text("Back to the Home page").clicked() {
        actions.push(Action::Home);
    }
    let btn = tool_button(ui, "▤", "Sessions", false, true).on_hover_text("Save this comparison, or open a saved or recent one");
    let id = ui.make_persistent_id("session_name");
    let mut name: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    egui::Popup::menu(&btn).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(280.0);
        ui.label(egui::RichText::new("Save this comparison").strong());
        if name.is_empty() {
            if let Some(c) = &current {
                name = crate::home::label_for(c);
            }
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut name).desired_width(190.0));
            let save = ui.add_enabled(current.is_some(), egui::Button::new("Save")).on_disabled_hover_text("Load a file on at least one side first");
            if save.clicked() && !name.trim().is_empty() {
                if let Some(c) = &current {
                    actions.push(Action::SaveSession(name.trim().to_string(), c.clone()));
                    ui.close();
                }
            }
        });
        ui.separator();
        ui.label(egui::RichText::new("Saved sessions").strong());
        if env.sessions.is_empty() {
            ui.label(egui::RichText::new("None yet").color(env.pal.muted));
        }
        for (i, (n, r)) in env.sessions.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.button(n).on_hover_text(format!("{}\n{}", r.left, r.right)).clicked() {
                    actions.push(Action::OpenRecent(r.clone()));
                    ui.close();
                }
                if ui.small_button("✕").on_hover_text("Forget this session").clicked() {
                    actions.push(Action::DeleteSession(i));
                }
            });
        }
        ui.separator();
        ui.label(egui::RichText::new("Recent").strong());
        if env.recent_runs.is_empty() {
            ui.label(egui::RichText::new("Nothing opened yet").color(env.pal.muted));
        }
        for r in &env.recent_runs {
            let text = format!("{}  ·  {}", r.kind, crate::home::label_for(r));
            if ui.button(text).on_hover_text(format!("{}\n{}", r.left, r.right)).clicked() {
                actions.push(Action::OpenRecent(r.clone()));
                ui.close();
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, name));
}
/// What a tab has open, in the form a session is saved in; None while both sides are empty.
pub fn recent_of(kind: &str, left: &str, right: &str, base: &str) -> Option<Recent> {
    (!left.is_empty() || !right.is_empty()).then(|| Recent { kind: kind.into(), left: left.into(), right: right.into(), base: base.into(), ..Default::default() })
}