//! Picture comparison: side by side, difference map and blended overlay.

use crate::util;
use crate::chrome;
use crate::{Action, Cmd, Env, Info};
use eframe::egui::{self, Align2, Color32, ColorImage, FontId, Key, Panel, Pos2, Rect, Sense, TextEdit, TextureHandle, TextureOptions, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Side,
    Difference,
    Overlay,
}

pub struct ImageTab {
    pub left_path: String,
    pub right_path: String,
    left: Option<image::RgbaImage>,
    right: Option<image::RgbaImage>,
    tex_l: Option<TextureHandle>,
    tex_r: Option<TextureHandle>,
    tex_d: Option<TextureHandle>,
    mode: Mode,
    tolerance: u8,
    blend: f32,
    zoom: f32,
    fit: bool,
    diff_pixels: usize,
    total_pixels: usize,
    dirty: bool,
    status: String,
    pending: Vec<Cmd>,
}

fn load(path: &str) -> Result<Option<image::RgbaImage>, String> {
    if path.is_empty() {
        return Ok(None);
    }
    image::open(path).map(|i| Some(i.to_rgba8())).map_err(|e| format!("{path}: {e}"))
}

fn to_color(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

impl ImageTab {
    pub fn new(left: &str, right: &str) -> Self {
        let mut t = Self::empty(left, right);
        t.reload();
        t
    }

    fn empty(left: &str, right: &str) -> Self {
        Self {
            left_path: left.into(),
            right_path: right.into(),
            left: None,
            right: None,
            tex_l: None,
            tex_r: None,
            tex_d: None,
            mode: Mode::Side,
            tolerance: 3,
            blend: 0.5,
            zoom: 1.0,
            fit: true,
            diff_pixels: 0,
            total_pixels: 0,
            dirty: true,
            status: String::new(),
            pending: Vec::new(),
        }
    }

    pub fn from_images(l: image::RgbaImage, r: image::RgbaImage) -> Self {
        let mut t = Self::empty("", "");
        t.left = Some(l);
        t.right = Some(r);
        t.dirty = true;
        t
    }

    pub fn title(&self) -> String {
        let n = |p: &str, d: &str| if p.is_empty() { d.to_string() } else { util::file_name(p) };
        format!("{} ↔ {} (picture)", n(&self.left_path, "Left"), n(&self.right_path, "Right"))
    }

    fn reload(&mut self) {
        self.status.clear();
        match load(&self.left_path) {
            Ok(i) => self.left = i,
            Err(e) => self.status = e,
        }
        match load(&self.right_path) {
            Ok(i) => self.right = i,
            Err(e) => self.status = e,
        }
        self.dirty = true;
    }

    fn rebuild(&mut self, ctx: &egui::Context) {
        let opts = TextureOptions::NEAREST;
        self.tex_l = self.left.as_ref().map(|i| ctx.load_texture("img_l", to_color(i), opts));
        self.tex_r = self.right.as_ref().map(|i| ctx.load_texture("img_r", to_color(i), opts));
        self.tex_d = None;
        self.diff_pixels = 0;
        self.total_pixels = 0;
        if let (Some(l), Some(r)) = (&self.left, &self.right) {
            let w = l.width().max(r.width());
            let h = l.height().max(r.height());
            let mut px = Vec::with_capacity((w * h) as usize);
            // Tolerance is shown in percent (0-100).
            let tol = (self.tolerance as i32 * 255 + 50) / 100;
            for y in 0..h {
                for x in 0..w {
                    let a = (x < l.width() && y < l.height()).then(|| l.get_pixel(x, y).0);
                    let b = (x < r.width() && y < r.height()).then(|| r.get_pixel(x, y).0);
                    let c = match (a, b) {
                        (Some(a), Some(b)) => {
                            let d = (0..4).map(|k| (a[k] as i32 - b[k] as i32).abs()).max().unwrap_or(0);
                            if d > tol {
                                self.diff_pixels += 1;
                                Color32::from_rgb(230, 50, 70)
                            } else {
                                let g = ((a[0] as u32 * 30 + a[1] as u32 * 59 + a[2] as u32 * 11) / 100) as u8;
                                Color32::from_gray(g / 3 + 40)
                            }
                        }
                        _ => {
                            self.diff_pixels += 1;
                            Color32::from_rgb(230, 50, 200)
                        }
                    };
                    px.push(c);
                }
            }
            self.total_pixels = (w * h) as usize;
            self.tex_d = Some(ctx.load_texture(
                "img_d",
                ColorImage::new([w as usize, h as usize], px),
                opts,
            ));
        }
        self.dirty = false;
    }

    pub fn command(&mut self, cmd: Cmd) {
        self.pending.push(cmd);
    }

    fn difference(&self) -> String {
        match (self.total_pixels, self.diff_pixels) {
            (0, _) => "Load two pictures to compare them".into(),
            (_, 0) => "Pictures match".into(),
            (all, n) => format!("{n} pixels differ ({:.2}%)", n as f64 * 100.0 / all as f64),
        }
    }

    pub fn info(&self) -> Info {
        let name = |p: &str| if p.is_empty() { "Not chosen".to_string() } else { p.to_string() };
        let dim = |i: &Option<image::RgbaImage>| i.as_ref().map(|i| format!("{}×{}", i.width(), i.height())).unwrap_or_else(|| "none".into());
        vec![
            ("Left picture", name(&self.left_path)),
            ("Right picture", name(&self.right_path)),
            ("Dimensions", format!("{} left, {} right", dim(&self.left), dim(&self.right))),
            ("Tolerance", format!("{} %", self.tolerance)),
            ("Result", self.difference()),
        ]
    }

    pub fn status_line(&self) -> String {
        if self.status.is_empty() { self.difference() } else { self.status.clone() }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, env: &Env, actions: &mut Vec<Action>) {
        let mut reload = false;
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Cmd::Reload => reload = true,
                Cmd::Swap => {
                    std::mem::swap(&mut self.left_path, &mut self.right_path);
                    std::mem::swap(&mut self.left, &mut self.right);
                    self.dirty = true;
                }
                _ => {}
            }
        }
        if self.dirty {
            self.rebuild(&ui.ctx().clone());
        }
        let mut rebuild = false;
        Panel::top(ui.scope_id().with("img_top")).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                chrome::session_buttons(ui, env, actions, chrome::recent_of("image", &self.left_path, &self.right_path, ""));
            });
            ui.columns(2, |cols| {
                for (idx, col) in cols.iter_mut().enumerate() {
                    col.horizontal(|ui| {
                        let w = (ui.available_width() - 80.0).max(60.0);
                        let path = if idx == 1 { &mut self.right_path } else { &mut self.left_path };
                        let resp = ui.add(TextEdit::singleline(path).desired_width(w).hint_text("Image path"));
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            reload = true;
                        }
                        if ui.button("Browse…").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "gif"])
                                .pick_file()
                            {
                                *path = p.to_string_lossy().into_owned();
                                reload = true;
                            }
                        }
                    });
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.mode, Mode::Side, "Side by side");
                ui.selectable_value(&mut self.mode, Mode::Difference, "Difference");
                ui.selectable_value(&mut self.mode, Mode::Overlay, "Ghost overlay");
                ui.separator();
                let r = ui.add(egui::Slider::new(&mut self.tolerance, 0..=100).suffix(" %").text("Tolerance"));
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    rebuild = true;
                }
                if self.mode == Mode::Overlay {
                    ui.add(egui::Slider::new(&mut self.blend, 0.0..=1.0).text("Blend"));
                }
                ui.separator();
                ui.checkbox(&mut self.fit, "Fit to window");
                if !self.fit {
                    ui.add(egui::Slider::new(&mut self.zoom, 0.1..=8.0).logarithmic(true).text("Zoom"));
                }
                if ui.button("Reload").clicked() {
                    reload = true;
                }
            });
            ui.add_space(2.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            #[derive(Clone, Copy, PartialEq)]
            enum Pane {
                Left,
                Right,
                Diff,
                Ghost,
            }
            let pal = &env.pal;
            let area = ui.available_rect_before_wrap();
            let side_by_side = self.mode == Mode::Side;
            let gutter = if side_by_side { 34.0 } else { 0.0 };
            let cap_h = 28.0;
            let pane_w = if side_by_side { ((area.width() - gutter) / 2.0).floor() } else { area.width() };
            let (lw, lh) = self.left.as_ref().map(|i| (i.width(), i.height())).unwrap_or((1, 1));
            let (rw, rh) = self.right.as_ref().map(|i| (i.width(), i.height())).unwrap_or((1, 1));
            let name = |p: &str, d: &str| if p.is_empty() { d.to_string() } else { util::file_name(p) };
            let panes: Vec<Pane> = match self.mode {
                Mode::Side => vec![Pane::Left, Pane::Right],
                Mode::Difference => vec![Pane::Diff],
                Mode::Overlay => vec![Pane::Ghost],
            };
            let differs = self.diff_pixels > 0;
            let band_col = if differs { pal.changed_band } else { pal.muted };
            for (idx, pane) in panes.iter().enumerate() {
                let x0 = area.min.x + idx as f32 * (pane_w + gutter);
                let cap = Rect::from_min_size(Pos2::new(x0, area.min.y), Vec2::new(pane_w, cap_h));
                let body = Rect::from_min_max(Pos2::new(x0, area.min.y + cap_h), Pos2::new(x0 + pane_w, area.max.y));
                let (title, accent, src) = match pane {
                    Pane::Left => (
                        format!("{}  ·  {}", name(&self.left_path, "Left"), self.left.as_ref().map(|i| format!("{}×{}", i.width(), i.height())).unwrap_or_else(|| "no picture".into())),
                        pal.left_band,
                        (lw, lh),
                    ),
                    Pane::Right => (
                        format!("{}  ·  {}", name(&self.right_path, "Right"), self.right.as_ref().map(|i| format!("{}×{}", i.width(), i.height())).unwrap_or_else(|| "no picture".into())),
                        pal.right_band,
                        (rw, rh),
                    ),
                    Pane::Diff => (format!("Differences  ·  {}", self.difference()), band_col, self.tex_d.as_ref().map(|t| { let s = t.resolution(); (s[0] as u32, s[1] as u32) }).unwrap_or((1, 1))),
                    Pane::Ghost => (format!("Ghost overlay  ·  blend {:.0} %", self.blend * 100.0), pal.accent, (lw, lh)),
                };
                let p = ui.painter();
                p.rect_filled(cap, 0.0, accent.gamma_multiply(0.22));
                p.rect_filled(Rect::from_min_size(cap.min, Vec2::new(3.0, cap_h)), 0.0, accent);
                p.with_clip_rect(cap).text(Pos2::new(cap.min.x + 12.0, cap.center().y), Align2::LEFT_CENTER, title, FontId::proportional(env.font * 0.95), ui.visuals().text_color());
                util::hatch(p, body, pal.filler_bg, pal.hatch);
                let scale = if self.fit {
                    ((body.width() - 16.0) / src.0 as f32).min((body.height() - 16.0) / src.1 as f32).min(8.0)
                } else {
                    self.zoom
                };
                let size = Vec2::new(src.0 as f32 * scale, src.1 as f32 * scale);
                let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
                let (tex_a, tex_b) = match pane {
                    Pane::Left => (self.tex_l.clone(), None),
                    Pane::Right => (self.tex_r.clone(), None),
                    Pane::Diff => (self.tex_d.clone(), None),
                    Pane::Ghost => (self.tex_l.clone(), self.tex_r.clone()),
                };
                let (blend, right_size) = ((self.blend * 255.0) as u8, Vec2::new(rw as f32 * scale, rh as f32 * scale));
                let paint = |p: &egui::Painter, r: Rect| {
                    if let Some(t) = &tex_a {
                        p.image(t.id(), r, uv, Color32::WHITE);
                    }
                    if let Some(t) = &tex_b {
                        p.image(t.id(), Rect::from_min_size(r.min, right_size), uv, Color32::from_white_alpha(blend));
                    }
                };
                if tex_a.is_none() {
                    ui.painter().with_clip_rect(body).text(body.center(), Align2::CENTER_CENTER, "No picture loaded", FontId::proportional(env.font), pal.muted);
                } else if self.fit {
                    let r = Rect::from_center_size(body.center(), size);
                    ui.painter().rect_stroke(r.expand(1.0), 0.0, egui::Stroke::new(1.0, pal.gutter), egui::StrokeKind::Outside);
                    paint(&ui.painter().with_clip_rect(body), r);
                } else {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                        egui::ScrollArea::both().id_salt(("img_pane", idx)).auto_shrink(false).show(ui, |ui| {
                            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                            paint(ui.painter(), r);
                        });
                    });
                }
                // the strip between the two pictures says whether they match
                if side_by_side && idx == 0 {
                    let g = Rect::from_min_max(Pos2::new(x0 + pane_w, area.min.y), Pos2::new(x0 + pane_w + gutter, area.max.y));
                    ui.painter().rect_filled(g, 0.0, band_col.gamma_multiply(0.2));
                    ui.painter().rect_filled(Rect::from_min_size(g.min, Vec2::new(3.0, g.height())), 0.0, band_col);
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(g.right() - 3.0, g.top()), Vec2::new(3.0, g.height())), 0.0, band_col);
                    ui.painter().text(Pos2::new(g.center().x, g.top() + cap_h / 2.0), Align2::CENTER_CENTER, if differs { "≠" } else { "=" }, FontId::proportional(env.font * 1.2), ui.visuals().text_color());
                }
            }
            ui.allocate_rect(area, Sense::hover());
        });        if reload {
            self.reload();
        } else if rebuild {
            self.dirty = true;
        }
    }
}
